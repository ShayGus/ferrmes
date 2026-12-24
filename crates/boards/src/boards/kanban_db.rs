//! `hermes_cli.kanban_db` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db:_lossy_text`
fn lossy_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:bytes")?)
            .await?
        {
            return world
                .call(
                    &value,
                    "decode",
                    Args::new([text("utf-8")]).with("errors", text("replace")),
                )
                .await;
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.kanban_db:_row_get`
fn row_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let col = locals.take("col");
        let default = locals.take("default");
        if row.is_none()
            || (!contains(
                world,
                &world.call(&row, "keys", Args::default()).await?,
                &col,
            )
            .await?)
        {
            return Ok(default.clone());
        }
        item(world, &row, &col).await
    })
}

/// `hermes_cli.kanban_db:_json_or`
fn json_or(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        if !world.is_true(&value).await? {
            return Ok(default.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "json:loads", Args::new([value.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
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

/// `hermes_cli.kanban_db:_json_dict`
fn json_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let parsed = call(
            world,
            "hermes_cli.kanban_db:_json_or",
            Args::new([value.clone(), NewDict::default().done()]),
        )
        .await?;
        Ok(
            if world
                .is_instance(&parsed, &world.name("builtins:dict")?)
                .await?
            {
                parsed.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.kanban_db:_env_int`
fn env_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let default = locals.take("default");
        let minimum = locals.take("minimum");
        let raw = world
            .call(
                &call(world, "os:environ.get", Args::new([name.clone(), text("")])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&raw).await? {
            let mut parsed = Val::None;
            let mut done_1 = block(async {
                parsed = call(world, "builtins:int", Args::new([raw.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(default.clone()));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if ordered(world, &parsed, &minimum, std::cmp::Ordering::is_ge).await? {
                return Ok(parsed.clone());
            }
        }
        Ok(default.clone())
    })
}

/// `hermes_cli.kanban_db:_git_out`
fn git_out(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let args_ = locals.take("args");
        let timeout = locals.take("timeout");
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = call(
                world,
                "subprocess:run",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    all_2.push(text("git"));
                    all_2.push(text("-C"));
                    all_2.push(call(world, "builtins:str", Args::new([cwd.clone()])).await?);
                    all_2.extend(world.items(&args_).await?);
                    all_2
                })])
                .with("capture_output", Val::Bool(true))
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8"))
                .with("errors", text("replace"))
                .with("timeout", timeout.clone())
                .with("check", Val::Bool(false)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        if !equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::None);
        }
        Ok({
            let first_4 = world
                .call(
                    &{
                        let first_5 = world.get(&result, "stdout").await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli.kanban_db:normalize_reasoning_effort`
fn normalize_reasoning_effort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effort = locals.take("effort");
        let valid_reasoning_efforts = world
            .look_up("hermes_constants:VALID_REASONING_EFFORTS")
            .await?;
        let value = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = effort.clone();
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
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&value).await? {
            return Ok(Val::None);
        }
        if (equal(world, &value, &text("none")).await?)
            || (contains(world, &valid_reasoning_efforts, &value).await?)
        {
            return Ok(value.clone());
        }
        let allowed = world
            .call(
                &text(", "),
                "join",
                Args::new([Val::tuple({
                    let mut all_2 = Vec::new();
                    all_2.push(text("none"));
                    all_2.extend(world.items(&valid_reasoning_efforts).await?);
                    all_2
                })]),
            )
            .await?;
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("reasoning_effort must be one of ");
                    shown_3 += &shown(world, &allowed, ' ', "").await?;
                    shown_3.push_str(", got ");
                    shown_3 += &shown(world, &effort, 'r', "").await?;
                    Val::from(shown_3)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.kanban_db:_assert_not_delegated_child_mutation`
fn assert_not_delegated_child_mutation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let kanban_path_is_fenced = world
            .look_up("agent.delegation_context:kanban_path_is_fenced")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &kanban_path_is_fenced,
                        "__call__",
                        Args::new([if path.is_none() {
                            call(world, "hermes_cli.kanban_db:kanban_home", Args::default()).await?
                        } else {
                            path.clone()
                        }]),
                    )
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:PermissionError",
                    Args::new([text(
                        "delegate_task child contexts cannot mutate Kanban tasks or boards",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_fire_kanban_lifecycle_hook`
fn fire_kanban_lifecycle_hook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let task_id = locals.take("task_id");
        let fields = locals.take("fields");
        let mut done_1 = block(async {
            let invoke_hook = world.look_up("hermes_cli.lifecycle:invoke_hook").await?;
            world
                .call(
                    &invoke_hook,
                    "__call__",
                    Args::new([event.clone()])
                        .with("task_id", task_id.clone())
                        .with(
                            "profile_name",
                            call(
                                world,
                                "hermes_cli.kanban_db:_hook_profile_name",
                                Args::default(),
                            )
                            .await?,
                        )
                        .all_named(&fields, world)
                        .await?,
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
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:_log").await?,
                            "debug",
                            Args::new([
                                text("kanban lifecycle hook %s failed: %s"),
                                event.clone(),
                                exc.clone(),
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

/// `hermes_cli.kanban_db:_fire_task_hook`
fn fire_task_hook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let task = locals.take("task");
        let task_id = locals.take("task_id");
        let run_id = locals.take("run_id");
        let fields = locals.take("fields");
        call(
            world,
            "hermes_cli.kanban_db:_fire_kanban_lifecycle_hook",
            Args::new([event.clone(), task_id.clone()])
                .with(
                    "board",
                    call(
                        world,
                        "hermes_cli.kanban_db:get_current_board",
                        Args::default(),
                    )
                    .await?,
                )
                .with(
                    "assignee",
                    if world.is_true(&task).await? {
                        world.get(&task, "assignee").await?
                    } else {
                        Val::None
                    },
                )
                .with("run_id", run_id.clone())
                .all_named(&fields, world)
                .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_hook_profile_name`
fn hook_profile_name(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_active_profile_name = world
            .look_up("hermes_cli.profiles:get_active_profile_name")
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&get_active_profile_name, "__call__", Args::default())
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("default")));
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

/// `hermes_cli.kanban_db:_kanban_observer_consumed`
fn kanban_observer_consumed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let mut done_1 = block(async {
            let has_hook = world.look_up("hermes_cli.lifecycle:has_hook").await?;
            return Ok(Flow::Return(
                world
                    .call(&has_hook, "__call__", Args::new([event.clone()]))
                    .await?,
            ));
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

/// `hermes_cli.kanban_db:_fire_worker_spawned_hook`
fn fire_worker_spawned_hook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task = locals.take("task");
        let workspace_path = locals.take("workspace_path");
        let pid = locals.take("pid");
        let board = locals.take("board");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db:_kanban_observer_consumed",
                    Args::new([text("on_kanban_worker_spawned")]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.kanban_db:_fire_kanban_lifecycle_hook",
                Args::new([
                    text("on_kanban_worker_spawned"),
                    world.get(&task, "id").await?,
                ])
                .with("board", {
                    let first_2 = board.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        call(
                            world,
                            "hermes_cli.kanban_db:get_current_board",
                            Args::default(),
                        )
                        .await?
                    }
                })
                .with("assignee", world.get(&task, "assignee").await?)
                .with(
                    "run_id",
                    call(
                        world,
                        "hermes_cli.kanban_db:_current_run_id",
                        Args::new([conn.clone(), world.get(&task, "id").await?]),
                    )
                    .await?,
                )
                .with(
                    "worker_pid",
                    if world.is_true(&pid).await? {
                        call(world, "builtins:int", Args::new([pid.clone()])).await?
                    } else {
                        Val::None
                    },
                )
                .with(
                    "workspace_path",
                    call(world, "builtins:str", Args::new([workspace_path.clone()])).await?,
                ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:_log").await?,
                            "debug",
                            Args::new([text("kanban worker spawned hook failed: %s"), exc.clone()]),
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

/// `hermes_cli.kanban_db:notify_task_updated`
fn notify_task_updated(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let changed_fields = locals.take("changed_fields");
        let board = locals.take("board");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db:_kanban_observer_consumed",
                    Args::new([text("on_kanban_task_updated")]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT assignee, current_run_id FROM tasks WHERE id = ?"),
                                Val::tuple([task_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            call(
                world,
                "hermes_cli.kanban_db:_fire_kanban_lifecycle_hook",
                Args::new([text("on_kanban_task_updated"), task_id.clone()])
                    .with("board", {
                        let first_2 = board.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            call(
                                world,
                                "hermes_cli.kanban_db:get_current_board",
                                Args::default(),
                            )
                            .await?
                        }
                    })
                    .with(
                        "assignee",
                        if world.is_true(&row).await? {
                            item(world, &row, &text("assignee")).await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "run_id",
                        if world.is_true(&row).await? {
                            item(world, &row, &text("current_run_id")).await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "changed_fields",
                        call(world, "builtins:list", Args::new([changed_fields.clone()])).await?,
                    ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:_log").await?,
                            "debug",
                            Args::new([text("kanban task updated hook failed: %s"), exc.clone()]),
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

/// `hermes_cli.kanban_db:_fire_dispatch_tick_hook`
fn fire_dispatch_tick_hook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let mut board = locals.take("board");
        let dry_run = locals.take("dry_run");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db:_kanban_observer_consumed",
                    Args::new([text("on_kanban_dispatch_tick")]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let invoke_hook = world.look_up("hermes_cli.lifecycle:invoke_hook").await?;
            let profile_name = call(
                world,
                "hermes_cli.kanban_db:_hook_profile_name",
                Args::default(),
            )
            .await?;
            if board.is_none() {
                let mut done_2 = block(async {
                    board = call(
                        world,
                        "hermes_cli.kanban_db:get_current_board",
                        Args::default(),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_3) = &done_2 {
                    let error_3 = error_3.clone();
                    if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                        done_2 = block(async {
                            board = Val::None;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_2? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            let mut outcome = text("ok");
            if world
                .is_true(&world.get(&result, "skipped_locked").await?)
                .await?
            {
                outcome = text("skipped_locked");
            } else if !({
                let mut found_4 = false;
                let mut each_6 = Each::of(
                    world,
                    &world
                        .look_up("hermes_cli.kanban_db:_TICK_ACTIVITY_FIELDS")
                        .await?,
                )
                .await?;
                'search_5: while let Some(thing_7) = each_6.next(world).await? {
                    let f = thing_7;
                    if world
                        .is_true(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([result.clone(), f.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        found_4 = true;
                        break 'search_5;
                    }
                }
                found_4
            }) {
                outcome = text("idle");
            }
            world
                .call(
                    &invoke_hook,
                    "__call__",
                    Args::new([text("on_kanban_dispatch_tick")])
                        .with("board", board.clone())
                        .with("profile_name", profile_name.clone())
                        .with(
                            "dry_run",
                            call(world, "builtins:bool", Args::new([dry_run.clone()])).await?,
                        )
                        .with("outcome", outcome.clone())
                        .with("result", result.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_8.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:_log").await?,
                            "debug",
                            Args::new([text("kanban dispatch tick hook failed: %s"), exc.clone()]),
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

/// `hermes_cli.kanban_db:_resolve_claim_ttl_seconds`
fn resolve_claim_ttl_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ttl_seconds = locals.take("ttl_seconds");
        if !ttl_seconds.is_none() {
            return call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(1),
                    call(world, "builtins:int", Args::new([ttl_seconds.clone()])).await?,
                ]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.kanban_db:_env_int",
            Args::new([
                text("HERMES_KANBAN_CLAIM_TTL_SECONDS"),
                world
                    .look_up("hermes_cli.kanban_db:DEFAULT_CLAIM_TTL_SECONDS")
                    .await?,
            ])
            .with("minimum", Val::Int(1)),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:_resolve_crash_grace_seconds`
fn resolve_crash_grace_seconds(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.kanban_db:_env_int",
            Args::new([
                text("HERMES_KANBAN_CRASH_GRACE_SECONDS"),
                world
                    .look_up("hermes_cli.kanban_db:DEFAULT_CRASH_GRACE_SECONDS")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:_resolve_rate_limit_cooldown_seconds`
fn resolve_rate_limit_cooldown_seconds(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.kanban_db:_env_int",
            Args::new([
                text("HERMES_KANBAN_RATE_LIMIT_COOLDOWN_SECONDS"),
                world
                    .look_up("hermes_cli.kanban_db:DEFAULT_RATE_LIMIT_COOLDOWN_SECONDS")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:pin_first_board_resolution`
fn pin_first_board_resolution(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db:_PIN_FIRST_BOARD_RESOLUTION")
                    .await?,
                "set",
                Args::new([Val::Bool(true)]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db:_PIN_FIRST_BOARD_RESOLUTION")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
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

/// `hermes_cli.kanban_db:scoped_current_board`
fn scoped_current_board(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db:_CURRENT_BOARD_OVERRIDE")
                    .await?,
                "set",
                Args::new([slug.clone()]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db:_CURRENT_BOARD_OVERRIDE")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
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

/// `hermes_cli.kanban_db:_normalize_board_slug`
fn normalize_board_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let s = if !slug.is_none() {
            world
                .call(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([slug.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        if !world.is_true(&s).await? {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_db:_BOARD_SLUG_RE").await?,
                        "match",
                        Args::new([s.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("invalid board slug ");
shown_1 += &shown(world, &slug, 'r', "").await?;
shown_1.push_str(": must be 1-64 chars, lowercase alphanumerics / hyphens / underscores, not starting with '-' or '_'");
Val::from(shown_1) }])).await?).await);
        }
        Ok(s.clone())
    })
}

/// `hermes_cli.kanban_db:_slug_or_default`
fn slug_or_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.kanban_db:_normalize_board_slug",
                Args::new([board.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.look_up("hermes_cli.kanban_db:DEFAULT_BOARD").await?
            }
        })
    })
}

/// `hermes_cli.kanban_db:_require_slug`
fn require_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let normed = call(
            world,
            "hermes_cli.kanban_db:_normalize_board_slug",
            Args::new([slug.clone()]),
        )
        .await?;
        if !world.is_true(&normed).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("board slug is required")]),
                )
                .await?,
            )
            .await);
        }
        Ok(normed.clone())
    })
}

/// `hermes_cli.kanban_db:kanban_home`
fn kanban_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let override_ = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_KANBAN_HOME"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&override_).await? {
            return world
                .call(
                    &call(
                        world,
                        "hermes_cli.kanban_db:Path",
                        Args::new([override_.clone()]),
                    )
                    .await?,
                    "expanduser",
                    Args::default(),
                )
                .await;
        }
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        world
            .call(&get_default_hermes_root, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.kanban_db:boards_root`
fn boards_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(world, "hermes_cli.kanban_db:kanban_home", Args::default()).await?,
                &text("kanban"),
            )
            .await?,
            &text("boards"),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:current_board_path`
fn current_board_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(world, "hermes_cli.kanban_db:kanban_home", Args::default()).await?,
                &text("kanban"),
            )
            .await?,
            &text("current"),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:get_current_board`
fn get_current_board(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let existing = world.closure(
            "hermes_cli.kanban_db:get_current_board.<locals>._existing",
            &[],
            get_current_board_existing,
            vec![Param {
                name: "candidate",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .call(
                        &{
                            let first_3 = world
                                .call(
                                    &world
                                        .look_up("hermes_cli.kanban_db:_CURRENT_BOARD_OVERRIDE")
                                        .await?,
                                    "get",
                                    Args::default(),
                                )
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                world
                    .call(
                        &call(
                            world,
                            "os:environ.get",
                            Args::new([text("HERMES_KANBAN_BOARD"), text("")]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let candidate = thing_2;
            let found = world
                .call(&existing, "__call__", Args::new([candidate.clone()]))
                .await?;
            if world.is_true(&found).await? {
                return Ok(found.clone());
            }
        }
        let mut done_4 = block(async {
            let f = call(
                world,
                "hermes_cli.kanban_db:current_board_path",
                Args::default(),
            )
            .await?;
            if world
                .is_true(&world.call(&f, "exists", Args::default()).await?)
                .await?
            {
                let val = world
                    .call(
                        &world
                            .call(
                                &f,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&val).await? {
                    let mut done_5 = block(async {
                        let normed = call(
                            world,
                            "hermes_cli.kanban_db:_normalize_board_slug",
                            Args::new([val.clone()]),
                        )
                        .await?;
                        if world.is_true(&normed).await?
                            && world
                                .is_true(
                                    &call(
                                        world,
                                        "hermes_cli.kanban_db:board_exists",
                                        Args::new([normed.clone()]),
                                    )
                                    .await?,
                                )
                                .await?
                        {
                            return Ok(Flow::Return(normed.clone()));
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_6) = &done_5 {
                        let error_6 = error_6.clone();
                        if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                            done_5 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    match done_5? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_4 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                done_4 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.look_up("hermes_cli.kanban_db:DEFAULT_BOARD").await
    })
}

/// `hermes_cli.kanban_db:get_current_board.<locals>._existing`
fn get_current_board_existing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        if !world.is_true(&candidate).await? {
            return Ok(Val::None);
        }
        let mut normed = Val::None;
        let mut done_1 = block(async {
            normed = call(
                world,
                "hermes_cli.kanban_db:_normalize_board_slug",
                Args::new([candidate.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        if !(world.is_true(&normed).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db:board_exists",
                        Args::new([normed.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.kanban_db:read_board_metadata",
                            Args::new([normed.clone()]),
                        )
                        .await?,
                        "get",
                        Args::new([text("archived")]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        Ok(normed.clone())
    })
}

/// `hermes_cli.kanban_db:set_current_board`
fn set_current_board(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        call(
            world,
            "hermes_cli.kanban_db:_assert_not_delegated_child_mutation",
            Args::default(),
        )
        .await?;
        let normed = call(
            world,
            "hermes_cli.kanban_db:_require_slug",
            Args::new([slug.clone()]),
        )
        .await?;
        let path = call(
            world,
            "hermes_cli.kanban_db:current_board_path",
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
                "write_text",
                Args::new([op(world, Op::Add, &normed, &text("\n")).await?])
                    .with("encoding", text("utf-8")),
            )
            .await?;
        Ok(path.clone())
    })
}

/// `hermes_cli.kanban_db:clear_current_board`
fn clear_current_board(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.kanban_db:_assert_not_delegated_child_mutation",
            Args::default(),
        )
        .await?;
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
                        "hermes_cli.kanban_db:current_board_path",
                        Args::default(),
                    )
                    .await?,
                    "unlink",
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

/// `hermes_cli.kanban_db:board_dir`
fn board_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        op(
            world,
            Op::Div,
            &call(world, "hermes_cli.kanban_db:boards_root", Args::default()).await?,
            &call(
                world,
                "hermes_cli.kanban_db:_slug_or_default",
                Args::new([board.clone()]),
            )
            .await?,
        )
        .await
    })
}

/// `hermes_cli.kanban_db:board_exists`
fn board_exists(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        let slug = call(
            world,
            "hermes_cli.kanban_db:_slug_or_default",
            Args::new([board.clone()]),
        )
        .await?;
        if equal(
            world,
            &slug,
            &world.look_up("hermes_cli.kanban_db:DEFAULT_BOARD").await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_cli.kanban_db:_dir_holds_board",
            Args::new([call(
                world,
                "hermes_cli.kanban_db:board_dir",
                Args::new([slug.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:_explicit_board_slug`
fn explicit_board_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        if !board.is_none() {
            return call(
                world,
                "hermes_cli.kanban_db:_normalize_board_slug",
                Args::new([board.clone()]),
            )
            .await;
        }
        let ctx = world
            .call(
                &{
                    let first_1 = world
                        .call(
                            &world
                                .look_up("hermes_cli.kanban_db:_CURRENT_BOARD_OVERRIDE")
                                .await?,
                            "get",
                            Args::default(),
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
        if world.is_true(&ctx).await? {
            let mut done_2 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban_db:_normalize_board_slug",
                        Args::new([ctx.clone()]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                    done_2 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_explicit_board_intent_pinned`
fn explicit_board_intent_pinned(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_db:_PIN_FIRST_BOARD_RESOLUTION")
                            .await?,
                        "get",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let explicit_board_intent_is_pinned = world
            .look_up("agent.delegation_context:explicit_board_intent_is_pinned")
            .await?;
        world
            .call(
                &explicit_board_intent_is_pinned,
                "__call__",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.kanban_db:_board_path`
fn board_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_var = locals.take("env_var");
        let board = locals.take("board");
        let default_parts = locals.take("default_parts");
        let leaf = locals.take("leaf");
        let pin = if world.is_true(&env_var).await? {
            world
                .call(
                    &call(
                        world,
                        "os:environ.get",
                        Args::new([env_var.clone(), text("")]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        let mut slug = call(
            world,
            "hermes_cli.kanban_db:_explicit_board_slug",
            Args::new([board.clone()]),
        )
        .await?;
        if world.is_true(&pin).await?
            && (slug.is_none()
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db:_explicit_board_intent_pinned",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?)
        {
            return world
                .call(
                    &call(world, "hermes_cli.kanban_db:Path", Args::new([pin.clone()])).await?,
                    "expanduser",
                    Args::default(),
                )
                .await;
        }
        if slug.is_none() {
            slug = call(
                world,
                "hermes_cli.kanban_db:get_current_board",
                Args::default(),
            )
            .await?;
        }
        if equal(
            world,
            &slug,
            &world.look_up("hermes_cli.kanban_db:DEFAULT_BOARD").await?,
        )
        .await?
        {
            return world
                .call(
                    &call(world, "hermes_cli.kanban_db:kanban_home", Args::default()).await?,
                    "joinpath",
                    Args::default().all(&default_parts, world).await?,
                )
                .await;
        }
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.kanban_db:board_dir",
                Args::new([slug.clone()]),
            )
            .await?,
            &leaf,
        )
        .await
    })
}

/// `hermes_cli.kanban_db:kanban_db_path`
fn kanban_db_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        call(
            world,
            "hermes_cli.kanban_db:_board_path",
            Args::new([
                text("HERMES_KANBAN_DB"),
                board.clone(),
                Val::tuple([text("kanban.db")]),
                text("kanban.db"),
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:workspaces_root`
fn workspaces_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        call(
            world,
            "hermes_cli.kanban_db:_board_path",
            Args::new([
                text("HERMES_KANBAN_WORKSPACES_ROOT"),
                board.clone(),
                Val::tuple([text("kanban"), text("workspaces")]),
                text("workspaces"),
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:attachments_root`
fn attachments_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        call(
            world,
            "hermes_cli.kanban_db:_board_path",
            Args::new([
                text("HERMES_KANBAN_ATTACHMENTS_ROOT"),
                board.clone(),
                Val::tuple([text("kanban"), text("attachments")]),
                text("attachments"),
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:task_attachments_dir`
fn task_attachments_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let board = locals.take("board");
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.kanban_db:attachments_root",
                Args::default().with("board", board.clone()),
            )
            .await?,
            &task_id,
        )
        .await
    })
}

/// `hermes_cli.kanban_db:worker_logs_dir`
fn worker_logs_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        call(
            world,
            "hermes_cli.kanban_db:_board_path",
            Args::new([
                Val::None,
                board.clone(),
                Val::tuple([text("kanban"), text("logs")]),
                text("logs"),
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:Task.from_row`
fn task_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let row = locals.shared("row");
        let g = world.closure(
            "hermes_cli.kanban_db:Task.from_row.<locals>.<lambda>",
            &[],
            task_from_row_lambda,
            vec![
                Param {
                    name: "col",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "default",
                    kind: "",
                    default: Some(Val::None),
                },
            ],
            &[("row", &row)],
        );
        let parsed = call(
            world,
            "hermes_cli.kanban_db:_json_or",
            Args::new([world
                .call(&g, "__call__", Args::new([text("skills")]))
                .await?]),
        )
        .await?;
        let skills_value = if world
            .is_instance(&parsed, &world.name("builtins:list")?)
            .await?
        {
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &parsed).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let s = thing_3;
                    if !world.is_true(&s).await? {
                        continue;
                    }
                    all_1.push(call(world, "builtins:str", Args::new([s.clone()])).await?);
                }
                all_1
            })
        } else {
            Val::None
        };
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .all_named(
                        &{
                            let new_4 = NewDict::default();
                            let mut each_5 = Each::of(
                                world,
                                &world
                                    .look_up("hermes_cli.kanban_db:_TASK_REQUIRED_COLUMNS")
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let col = thing_6;
                                new_4.put(
                                    col.clone(),
                                    call(
                                        world,
                                        "hermes_cli.kanban_db:_lossy_text",
                                        Args::new([item(world, &row.get(), &col).await?]),
                                    )
                                    .await?,
                                );
                            }
                            new_4.done()
                        },
                        world,
                    )
                    .await?
                    .all_named(
                        &{
                            let new_7 = NewDict::default();
                            let mut each_8 = Each::of(
                                world,
                                &world
                                    .look_up("hermes_cli.kanban_db:_TASK_EPOCH_COLUMNS")
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_9) = each_8.next(world).await? {
                                let col = thing_9;
                                new_7.put(
                                    col.clone(),
                                    call(
                                        world,
                                        "hermes_cli.kanban_db:_to_epoch",
                                        Args::new([world
                                            .call(&g, "__call__", Args::new([col.clone()]))
                                            .await?]),
                                    )
                                    .await?,
                                );
                            }
                            new_7.done()
                        },
                        world,
                    )
                    .await?
                    .all_named(
                        &{
                            let new_10 = NewDict::default();
                            let mut each_11 = Each::of(
                                world,
                                &world
                                    .look_up("hermes_cli.kanban_db:_TASK_OPTIONAL_COLUMNS")
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_12) = each_11.next(world).await? {
                                let col = thing_12;
                                new_10.put(
                                    col.clone(),
                                    world.call(&g, "__call__", Args::new([col.clone()])).await?,
                                );
                            }
                            new_10.done()
                        },
                        world,
                    )
                    .await?
                    .all_named(
                        &{
                            let new_13 = NewDict::default();
                            let mut each_14 = Each::of(
                                world,
                                &world
                                    .look_up("hermes_cli.kanban_db:_TASK_EMPTY_IS_NULL_COLUMNS")
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_15) = each_14.next(world).await? {
                                let col = thing_15;
                                new_13.put(col.clone(), {
                                    let first_16 = world
                                        .call(&g, "__call__", Args::new([col.clone()]))
                                        .await?;
                                    if world.is_true(&first_16).await? {
                                        first_16
                                    } else {
                                        Val::None
                                    }
                                });
                            }
                            new_13.done()
                        },
                        world,
                    )
                    .await?
                    .with(
                        "consecutive_failures",
                        world
                            .call(
                                &g,
                                "__call__",
                                Args::new([
                                    text("consecutive_failures"),
                                    world
                                        .call(
                                            &g,
                                            "__call__",
                                            Args::new([text("spawn_failures"), Val::Int(0)]),
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                    )
                    .with(
                        "last_failure_error",
                        world
                            .call(
                                &g,
                                "__call__",
                                Args::new([
                                    text("last_failure_error"),
                                    world
                                        .call(&g, "__call__", Args::new([text("last_spawn_error")]))
                                        .await?,
                                ]),
                            )
                            .await?,
                    )
                    .with("skills", skills_value.clone())
                    .with(
                        "goal_mode",
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(&g, "__call__", Args::new([text("goal_mode")]))
                                .await?]),
                        )
                        .await?,
                    )
                    .with(
                        "block_recurrences",
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_17 = world
                                    .call(&g, "__call__", Args::new([text("block_recurrences")]))
                                    .await?;
                                if world.is_true(&first_17).await? {
                                    first_17
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    ),
            )
            .await
    })
}

/// `hermes_cli.kanban_db:Task.from_row.<locals>.<lambda>`
fn task_from_row_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let col = locals.take("col");
        let default = locals.take("default");
        let row = locals.shared("row");
        Ok(call(
            world,
            "hermes_cli.kanban_db:_lossy_text",
            Args::new([call(
                world,
                "hermes_cli.kanban_db:_row_get",
                Args::new([row.get(), col.clone(), default.clone()]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `hermes_cli.kanban_db:Run.from_row`
fn run_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let row = locals.take("row");
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .all_named(
                        &{
                            let new_1 = NewDict::default();
                            let mut each_2 = Each::of(
                                world,
                                &Val::tuple([
                                    text("task_id"),
                                    text("profile"),
                                    text("step_key"),
                                    text("status"),
                                    text("claim_lock"),
                                    text("worker_pid"),
                                    text("max_runtime_seconds"),
                                    text("outcome"),
                                    text("summary"),
                                    text("error"),
                                ]),
                            )
                            .await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let col = thing_3;
                                new_1.put(
                                    col.clone(),
                                    call(
                                        world,
                                        "hermes_cli.kanban_db:_lossy_text",
                                        Args::new([item(world, &row, &col).await?]),
                                    )
                                    .await?,
                                );
                            }
                            new_1.done()
                        },
                        world,
                    )
                    .await?
                    .all_named(
                        &{
                            let new_4 = NewDict::default();
                            let mut each_5 = Each::of(
                                world,
                                &Val::tuple([
                                    text("claim_expires"),
                                    text("last_heartbeat_at"),
                                    text("ended_at"),
                                ]),
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let col = thing_6;
                                new_4.put(
                                    col.clone(),
                                    call(
                                        world,
                                        "hermes_cli.kanban_db:_to_epoch",
                                        Args::new([item(world, &row, &col).await?]),
                                    )
                                    .await?,
                                );
                            }
                            new_4.done()
                        },
                        world,
                    )
                    .await?
                    .with(
                        "id",
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("id")).await?]),
                        )
                        .await?,
                    )
                    .with("started_at", {
                        let first_7 = call(
                            world,
                            "hermes_cli.kanban_db:_to_epoch",
                            Args::new([item(world, &row, &text("started_at")).await?]),
                        )
                        .await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            Val::Int(0)
                        }
                    })
                    .with(
                        "metadata",
                        call(
                            world,
                            "hermes_cli.kanban_db:_json_or",
                            Args::new([call(
                                world,
                                "hermes_cli.kanban_db:_lossy_text",
                                Args::new([item(world, &row, &text("metadata")).await?]),
                            )
                            .await?]),
                        )
                        .await?,
                    ),
            )
            .await
    })
}

/// `hermes_cli.kanban_db:Comment.from_row`
fn comment_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let r = locals.take("r");
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with("id", item(world, &r, &text("id")).await?)
                    .with("task_id", item(world, &r, &text("task_id")).await?)
                    .with(
                        "author",
                        call(
                            world,
                            "hermes_cli.kanban_db:_lossy_text",
                            Args::new([item(world, &r, &text("author")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "body",
                        call(
                            world,
                            "hermes_cli.kanban_db:_lossy_text",
                            Args::new([item(world, &r, &text("body")).await?]),
                        )
                        .await?,
                    )
                    .with("created_at", {
                        let first_1 = call(
                            world,
                            "hermes_cli.kanban_db:_to_epoch",
                            Args::new([item(world, &r, &text("created_at")).await?]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    }),
            )
            .await
    })
}

/// `hermes_cli.kanban_db:Attachment.from_row`
fn attachment_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let r = locals.take("r");
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with("id", item(world, &r, &text("id")).await?)
                    .with("task_id", item(world, &r, &text("task_id")).await?)
                    .with("filename", item(world, &r, &text("filename")).await?)
                    .with("stored_path", item(world, &r, &text("stored_path")).await?)
                    .with(
                        "content_type",
                        item(world, &r, &text("content_type")).await?,
                    )
                    .with("size", {
                        let first_1 = item(world, &r, &text("size")).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    })
                    .with("uploaded_by", item(world, &r, &text("uploaded_by")).await?)
                    .with("created_at", {
                        let first_2 = call(
                            world,
                            "hermes_cli.kanban_db:_to_epoch",
                            Args::new([item(world, &r, &text("created_at")).await?]),
                        )
                        .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::Int(0)
                        }
                    }),
            )
            .await
    })
}

/// `hermes_cli.kanban_db:Event.from_row`
fn event_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let row = locals.take("row");
        let run_id = call(
            world,
            "hermes_cli.kanban_db:_row_get",
            Args::new([row.clone(), text("run_id")]),
        )
        .await?;
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .with("id", item(world, &row, &text("id")).await?)
                    .with("task_id", item(world, &row, &text("task_id")).await?)
                    .with(
                        "kind",
                        call(
                            world,
                            "hermes_cli.kanban_db:_lossy_text",
                            Args::new([item(world, &row, &text("kind")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "payload",
                        call(
                            world,
                            "hermes_cli.kanban_db:_json_or",
                            Args::new([call(
                                world,
                                "hermes_cli.kanban_db:_lossy_text",
                                Args::new([item(world, &row, &text("payload")).await?]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .with("created_at", {
                        let first_1 = call(
                            world,
                            "hermes_cli.kanban_db:_to_epoch",
                            Args::new([item(world, &row, &text("created_at")).await?]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    })
                    .with(
                        "run_id",
                        call(
                            world,
                            "hermes_cli.kanban_db:_opt_int",
                            Args::new([run_id.clone()]),
                        )
                        .await?,
                    ),
            )
            .await
    })
}

/// `hermes_cli.kanban_db:_new_task_id`
fn new_task_id(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Add,
            &text("t_"),
            &call(world, "secrets:token_hex", Args::new([Val::Int(4)])).await?,
        )
        .await
    })
}

/// `hermes_cli.kanban_db:_claimer_id`
fn claimer_id(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let socket = world.look_up("socket").await?;
        let mut host = Val::None;
        let mut done_1 = block(async {
            host = {
                let first_2 = world.call(&socket, "gethostname", Args::default()).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("unknown")
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    host = text("unknown");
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
        Ok({
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &host, ' ', "").await?;
            shown_4.push_str(":");
            shown_4 += &shown(
                world,
                &call(world, "os:getpid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_4)
        })
    })
}

/// `hermes_cli.kanban_db:_host_prefix`
fn host_prefix(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &item(
                    world,
                    &world
                        .call(
                            &call(world, "hermes_cli.kanban_db:_claimer_id", Args::default())
                                .await?,
                            "split",
                            Args::new([text(":"), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(":");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban_db:_validate_model_override`
fn validate_model_override(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut model = locals.take("model");
        let mut provider = locals.take("provider");
        model = {
            let first_1 = world
                .call(
                    &{
                        let first_2 = model.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        };
        provider = {
            let first_3 = world
                .call(
                    &{
                        let first_4 = provider.clone();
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
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::None
            }
        };
        if world.is_true(&provider).await? && !world.is_true(&model).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("provider_override requires a model_override")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([model.clone(), provider.clone()]))
    })
}

/// `hermes_cli.kanban_db:_canonical_assignee`
fn canonical_assignee(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let assignee = locals.take("assignee");
        if assignee.is_none() {
            return Ok(Val::None);
        }
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        world
            .call(
                &normalize_profile_name,
                "__call__",
                Args::new([assignee.clone()]),
            )
            .await
    })
}

/// `hermes_cli.kanban_db:_resolve_project_link`
fn resolve_project_link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut project_id = locals.take("project_id");
        let project_source_task_id = locals.take("project_source_task_id");
        let mut workspace_kind = locals.take("workspace_kind");
        let workspace_path = locals.take("workspace_path");
        let owner = locals.take("owner");
        project_id = if !project_id.is_none() {
            {
                let first_1 = world
                    .call(
                        &call(world, "builtins:str", Args::new([project_id.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            }
        } else {
            Val::None
        };
        if !world.is_true(&project_id).await? {
            return Ok(Val::tuple([
                Val::None,
                Val::None,
                Val::None,
                workspace_kind.clone(),
            ]));
        }
        let pdb = world.look_up("hermes_cli.projects_db").await?;
        let mut project_repo = Val::None;
        let mut project_obj = call(
            world,
            "hermes_cli.kanban_db:lookup_project",
            Args::new([pdb.clone(), project_id.clone(), owner.clone()]),
        )
        .await?;
        if project_obj.is_none() && world.is_true(&project_source_task_id).await? {
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db:project_from_source_task",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.kanban_db:get_task",
                            Args::new([
                                conn.clone(),
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([project_source_task_id.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                        pdb.clone(),
                        project_id.clone(),
                        workspace_kind.clone(),
                        workspace_path.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            project_obj = part_2;
            project_repo = part_3;
            if !project_obj.is_none() && (equal(world, &workspace_kind, &text("scratch")).await?) {
                workspace_kind = text("worktree");
            }
        }
        if project_obj.is_none() {
            return Ok(Val::tuple([
                Val::None,
                Val::None,
                Val::None,
                workspace_kind.clone(),
            ]));
        }
        if (equal(world, &workspace_kind, &text("scratch")).await?)
            && world
                .is_true(&world.get(&project_obj, "primary_path").await?)
                .await?
        {
            workspace_kind = text("worktree");
        }
        if (equal(world, &workspace_kind, &text("worktree")).await?)
            && workspace_path.is_none()
            && world
                .is_true(&world.get(&project_obj, "primary_path").await?)
                .await?
        {
            project_repo = call(
                world,
                "builtins:str",
                Args::new([world.get(&project_obj, "primary_path").await?]),
            )
            .await?;
        }
        Ok(Val::tuple([
            world.get(&project_obj, "id").await?,
            project_obj.clone(),
            project_repo.clone(),
            workspace_kind.clone(),
        ]))
    })
}

/// `hermes_cli.kanban_db:_normalize_task_skills`
fn normalize_task_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skills = locals.take("skills");
        if skills.is_none() {
            return Ok(Val::None);
        }
        let cleaned = list(vec![]);
        let seen = call(world, "builtins:set", Args::default()).await?;
        let toolset_typos = list(vec![]);
        let mut each_1 = Each::of(world, &skills).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let s = thing_2;
            if !world.is_true(&s).await? {
                continue;
            }
            let name = world
                .call(
                    &call(world, "builtins:str", Args::new([s.clone()])).await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&name).await? {
                continue;
            }
            if contains(world, &name, &text(",")).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("skill name cannot contain comma: ");
                            shown_3 += &shown(world, &name, 'r', "").await?;
                            shown_3.push_str(
                                " (pass a list of separate names instead of a comma-joined string)",
                            );
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if contains(
                world,
                &world
                    .look_up("hermes_cli.kanban_db:KNOWN_TOOLSET_NAMES")
                    .await?,
                &world.call(&name, "casefold", Args::default()).await?,
            )
            .await?
            {
                world
                    .call(&toolset_typos, "append", Args::new([name.clone()]))
                    .await?;
                continue;
            }
            if contains(world, &seen, &name).await? {
                continue;
            }
            world.call(&seen, "add", Args::new([name.clone()])).await?;
            world
                .call(&cleaned, "append", Args::new([name.clone()]))
                .await?;
        }
        if world.is_true(&toolset_typos).await? {
            let quoted = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &toolset_typos).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let n = thing_6;
                            all_4.push(call(world, "builtins:repr", Args::new([n.clone()])).await?);
                        }
                        all_4
                    })]),
                )
                .await?;
            let noun = if equal(
                world,
                &call(world, "builtins:len", Args::new([toolset_typos.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                text("is a toolset name")
            } else {
                text("are toolset names")
            };
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_7 = String::new();
shown_7 += &shown(world, &quoted, ' ', "").await?;
shown_7.push_str(" ");
shown_7 += &shown(world, &noun, ' ', "").await?;
shown_7.push_str(", not skill name(s). Put toolsets in the assignee profile's `toolsets:` config instead of per-task skills. Skills are named skill bundles (e.g. `blogwatcher`, `github-code-review`); toolsets are runtime capabilities (e.g. `web`, `browser`, `terminal`).");
Val::from(shown_7) }])).await?).await);
        }
        Ok(cleaned.clone())
    })
}

/// `hermes_cli.kanban_db:create_task`
fn create_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let title = locals.take("title");
        let body = locals.take("body");
        let mut assignee = locals.take("assignee");
        let created_by = locals.take("created_by");
        let mut workspace_kind = locals.take("workspace_kind");
        let mut workspace_path = locals.take("workspace_path");
        let mut branch_name = locals.take("branch_name");
        let mut tenant = locals.take("tenant");
        let priority = locals.take("priority");
        let mut parents = locals.take("parents");
        let triage = locals.take("triage");
        let idempotency_key = locals.take("idempotency_key");
        let max_runtime_seconds = locals.take("max_runtime_seconds");
        let skills = locals.take("skills");
        let max_retries = locals.take("max_retries");
        let mut model_override = locals.take("model_override");
        let mut provider_override = locals.take("provider_override");
        let mut reasoning_effort = locals.take("reasoning_effort");
        let goal_mode = locals.take("goal_mode");
        let goal_max_turns = locals.take("goal_max_turns");
        let initial_status = locals.take("initial_status");
        let session_id = locals.take("session_id");
        let board = locals.take("board");
        let mut project_id = locals.take("project_id");
        let project_source_task_id = locals.take("project_source_task_id");
        let creator_task_id = locals.take("creator_task_id");
        let mut completion_contract = locals.take("completion_contract");
        let initial_task_state = world
            .look_up("hermes_cli.kanban_db_graph:initial_task_state")
            .await?;
        let inherit_creator_origin = world
            .look_up("hermes_cli.kanban_db_graph:inherit_creator_origin")
            .await?;
        let validate_contract = world
            .look_up("hermes_cli.kanban_pr_acceptance:validate_contract")
            .await?;
        completion_contract = world
            .call(
                &validate_contract,
                "__call__",
                Args::new([completion_contract.clone()]),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db:_validate_model_override",
                Args::new([model_override.clone(), provider_override.clone()]),
            )
            .await?,
        )
        .await?;
        model_override = part_1;
        provider_override = part_2;
        reasoning_effort = call(
            world,
            "hermes_cli.kanban_db:normalize_reasoning_effort",
            Args::new([reasoning_effort.clone()]),
        )
        .await?;
        assignee = call(
            world,
            "hermes_cli.kanban_db:_canonical_assignee",
            Args::new([assignee.clone()]),
        )
        .await?;
        if !world.is_true(&title).await?
            || !(world
                .is_true(&world.call(&title, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("title is required")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &world
                .look_up("hermes_cli.kanban_db:VALID_INITIAL_STATUSES")
                .await?,
            &initial_status,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("initial_status must be one of ");
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world
                                    .look_up("hermes_cli.kanban_db:VALID_INITIAL_STATUSES")
                                    .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db:board_project_link",
                Args::new([
                    world
                        .look_up("hermes_cli.kanban_db:_board_meta_for")
                        .await?,
                    board.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let board_project_id = part_4;
        let project_owner = part_5;
        if project_id.is_none() && (!equal(world, &workspace_kind, &text("scratch")).await?) {
            project_id = board_project_id.clone();
        }
        if workspace_kind.is_none() {
            workspace_kind = text("scratch");
        }
        if !contains(
            world,
            &world
                .look_up("hermes_cli.kanban_db:VALID_WORKSPACE_KINDS")
                .await?,
            &workspace_kind,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("workspace_kind must be one of ");
                        shown_6 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world
                                    .look_up("hermes_cli.kanban_db:VALID_WORKSPACE_KINDS")
                                    .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(", got ");
                        shown_6 += &shown(world, &workspace_kind, 'r', "").await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !branch_name.is_none() {
            branch_name = {
                let first_7 = world
                    .call(
                        &call(world, "builtins:str", Args::new([branch_name.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::None
                }
            };
        }
        if world.is_true(&branch_name).await?
            && (!equal(world, &workspace_kind, &text("worktree")).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("branch_name is only valid for worktree workspaces")]),
                )
                .await?,
            )
            .await);
        }
        let [part_8, part_9, part_10, part_11] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db:_resolve_project_link",
                Args::new([
                    conn.clone(),
                    project_id.clone(),
                    project_source_task_id.clone(),
                    workspace_kind.clone(),
                    workspace_path.clone(),
                ])
                .with(
                    "owner",
                    if world.is_true(&project_id).await?
                        && (equal(world, &project_id, &board_project_id).await?)
                    {
                        project_owner.clone()
                    } else {
                        Val::None
                    },
                ),
            )
            .await?,
        )
        .await?;
        project_id = part_8;
        let project_obj = part_9;
        let project_repo = part_10;
        workspace_kind = part_11;
        parents = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_12 = Vec::new();
                let mut each_13 = Each::of(world, &parents).await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    let p = thing_14;
                    if !world.is_true(&p).await? {
                        continue;
                    }
                    all_12.push(p.clone());
                }
                all_12
            })]),
        )
        .await?;
        let skills_list = call(
            world,
            "hermes_cli.kanban_db:_normalize_task_skills",
            Args::new([skills.clone()]),
        )
        .await?;
        if world.is_true(&idempotency_key).await? {
            let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM tasks WHERE idempotency_key = ? AND status != 'archived' ORDER BY created_at DESC LIMIT 1"), Val::tuple([idempotency_key.clone()])])).await?, "fetchone", Args::default()).await?;
            if world.is_true(&row).await? {
                return item(world, &row, &text("id")).await;
            }
        }
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        if workspace_path.is_none()
            && project_repo.is_none()
            && (contains(
                world,
                &set(world, vec![text("dir"), text("worktree")]).await?,
                &workspace_kind,
            )
            .await?)
        {
            let board_default = world
                .call(
                    &call(
                        world,
                        "hermes_cli.kanban_db:_board_meta_for",
                        Args::new([board.clone()]),
                    )
                    .await?,
                    "get",
                    Args::new([text("default_workdir")]),
                )
                .await?;
            if world.is_true(&board_default).await? {
                workspace_path =
                    call(world, "builtins:str", Args::new([board_default.clone()])).await?;
            }
        }
        let mut task_status = Val::None;
        let mut pid = Val::None;
        let mut gating = Val::None;
        let mut each_15 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(2)])).await?,
        )
        .await?;
        while let Some(thing_16) = each_15.next(world).await? {
            let attempt = thing_16;
            let task_id = call(world, "hermes_cli.kanban_db:_new_task_id", Args::default()).await?;
            let mut done_17 = block(async {
let scope_18 = call(world, "hermes_cli.kanban_db:write_txn", Args::new([conn.clone()]).with("allow_nested", Val::Bool(true))).await?;
enter(world, &scope_18).await?;
let done_19 = block(async {
let [part_20, part_21] = unpack(world, &world.call(&initial_task_state, "__call__", Args::new([conn.clone(), parents.clone(), initial_status.clone(), triage.clone(), tenant.clone()])).await?).await?;
task_status = part_20;
tenant = part_21;
if !project_obj.is_none() && (equal(world, &workspace_kind, &text("worktree")).await?) {
if world.is_true(&project_repo).await? && !world.is_true(&workspace_path).await? {
workspace_path = call(world, "posixpath:join", Args::new([project_repo.clone(), text(".worktrees"), task_id.clone()])).await?;
}
if !world.is_true(&branch_name).await? {
branch_name = call(world, "hermes_cli.kanban_db:_project_branch_name", Args::new([project_obj.clone(), task_id.clone(), title.clone()])).await?;
}
}
world.call(&conn, "execute", Args::new([text("\n                    INSERT INTO tasks (\n                        id, title, body, assignee, status, priority,\n                        created_by, created_at, workspace_kind, workspace_path,\n                        branch_name, project_id, tenant, idempotency_key,\n                        max_runtime_seconds,\n                        skills, max_retries, model_override, provider_override,\n                        reasoning_effort,\n                        goal_mode, goal_max_turns, session_id, completion_contract\n                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)\n                    "), Val::tuple([task_id.clone(), world.call(&title, "strip", Args::default()).await?, body.clone(), assignee.clone(), task_status.clone(), priority.clone(), created_by.clone(), now.clone(), workspace_kind.clone(), workspace_path.clone(), branch_name.clone(), project_id.clone(), tenant.clone(), idempotency_key.clone(), call(world, "hermes_cli.kanban_db:_opt_int", Args::new([max_runtime_seconds.clone()])).await?, if !skills_list.is_none() { call(world, "json:dumps", Args::new([skills_list.clone()])).await? } else { Val::None }, call(world, "hermes_cli.kanban_db:_opt_int", Args::new([max_retries.clone()])).await?, model_override.clone(), provider_override.clone(), reasoning_effort.clone(), if world.is_true(&goal_mode).await? { Val::Int(1) } else { Val::Int(0) }, call(world, "hermes_cli.kanban_db:_opt_int", Args::new([goal_max_turns.clone()])).await?, session_id.clone(), completion_contract.clone()])])).await?;
let mut each_22 = Each::of(world, &parents).await?;
while let Some(thing_23) = each_22.next(world).await? {
pid = thing_23;
call(world, "hermes_cli.kanban_db:_link", Args::new([conn.clone(), pid.clone(), task_id.clone()])).await?;
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("created"), { let new_24 = NewDict::default();
new_24.put(text("assignee"), assignee.clone());
new_24.put(text("status"), task_status.clone());
new_24.put(text("parents"), call(world, "builtins:list", Args::new([parents.clone()])).await?);
new_24.put(text("creator_task_id"), creator_task_id.clone());
new_24.put(text("tenant"), tenant.clone());
new_24.put(text("workspace_kind"), workspace_kind.clone());
new_24.put(text("workspace_path"), workspace_path.clone());
new_24.put(text("branch_name"), branch_name.clone());
new_24.put(text("project_id"), project_id.clone());
new_24.put(text("skills"), if world.is_true(&skills_list).await? { call(world, "builtins:list", Args::new([skills_list.clone()])).await? } else { Val::None });
new_24.put(text("goal_mode"), { let first_25 = call(world, "builtins:bool", Args::new([goal_mode.clone()])).await?;
if world.is_true(&first_25).await? { first_25 } else { Val::None } });
new_24.put(text("model_override"), model_override.clone());
new_24.put(text("provider_override"), provider_override.clone());
new_24.done() }])).await?;
if equal(world, &task_status, &text("blocked")).await? {
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("blocked"), { let new_26 = NewDict::default();
new_26.put(text("reason"), text("initial_status"));
new_26.put(text("status"), text("blocked"));
new_26.put(text("actor"), { let first_27 = created_by.clone();
if world.is_true(&first_27).await? { first_27 } else { text("user") } });
new_26.done() }])).await?;
}
if equal(world, &task_status, &text("todo")).await? {
gating = list({ let mut all_28 = Vec::new();
let mut each_29 = Each::of(world, &parents).await?;
while let Some(thing_30) = each_29.next(world).await? {
let p = thing_30;
if !(!contains(world, &Val::tuple([text("done"), text("archived")]), &call(world, "hermes_cli.kanban_db:_task_status", Args::new([conn.clone(), p.clone()])).await?).await?) { continue; }
all_28.push(p.clone());
}
all_28 });
if world.is_true(&gating).await? {
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("dependency_wait"), { let new_31 = NewDict::default();
new_31.put(text("reason"), text("parent_not_done"));
new_31.put(text("parent"), item(world, &gating, &Val::Int(0)).await?);
new_31.done() }])).await?;
}
}
world.call(&inherit_creator_origin, "__call__", Args::new([conn.clone(), task_id.clone(), creator_task_id.clone()]).with("created_at", now.clone())).await?;
call(world, "hermes_cli.kanban_db:_inherit_notify_subs", Args::new([conn.clone(), task_id.clone(), parents.clone()]).with("created_at", now.clone())).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_18, done_19).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
return Ok(Flow::Return(task_id.clone()));
}).await;
            if let Err(error_32) = &done_17 {
                let error_32 = error_32.clone();
                if takes(
                    world,
                    &error_32,
                    &world.look_up("sqlite3:IntegrityError").await?,
                )
                .await?
                {
                    done_17 = block(async {
                        if equal(world, &attempt, &Val::Int(1)).await? {
                            return Err(error_32.clone());
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_17? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:RuntimeError",
                Args::new([text("unreachable")]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.kanban_db:_board_meta_for`
fn board_meta_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        call(
            world,
            "hermes_cli.kanban_db:read_board_metadata",
            Args::new([if world.is_true(&board).await? {
                board.clone()
            } else {
                call(
                    world,
                    "hermes_cli.kanban_db:get_current_board",
                    Args::default(),
                )
                .await?
            }]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:_project_branch_name`
fn project_branch_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_obj = locals.take("project_obj");
        let task_id = locals.take("task_id");
        let title = locals.take("title");
        let pdb = world.look_up("hermes_cli.projects_db").await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &pdb,
                        "branch_name_for",
                        Args::new([project_obj.clone(), task_id.clone()]).with("title", {
                            let first_2 = title.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        }),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.kanban_db:_link`
fn link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parent_id = locals.take("parent_id");
        let child_id = locals.take("child_id");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT OR IGNORE INTO task_links (parent_id, child_id) VALUES (?, ?)"),
                    Val::tuple([parent_id.clone(), child_id.clone()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_missing_task_ids`
fn missing_task_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut ids = locals.take("ids");
        ids = call(world, "builtins:list", Args::new([ids.clone()])).await?;
        if !world.is_true(&ids).await? {
            return Ok(list(vec![]));
        }
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([op(
                    world,
                    Op::Mul,
                    &text("?"),
                    &call(world, "builtins:len", Args::new([ids.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        let rows = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str("SELECT id FROM tasks WHERE id IN (");
                                shown_1 += &shown(world, &placeholders, ' ', "").await?;
                                shown_1.push_str(")");
                                Val::from(shown_1)
                            },
                            ids.clone(),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        let present = set(world, {
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                all_2.push(item(world, &r, &text("id")).await?);
            }
            all_2
        })
        .await?;
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &ids).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let p = thing_7;
                if !(!contains(world, &present, &p).await?) {
                    continue;
                }
                all_5.push(p.clone());
            }
            all_5
        }))
    })
}

/// `hermes_cli.kanban_db:_inherit_notify_subs`
fn inherit_notify_subs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let child_id = locals.take("child_id");
        let parents = locals.take("parents");
        let created_at = locals.take("created_at");
        let parent_ids = call(
            world,
            "builtins:tuple",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &parents).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let p = thing_3;
                            if !world.is_true(&p).await? {
                                continue;
                            }
                            all_1.push(p.clone());
                        }
                        all_1
                    })]),
                )
                .await?]),
        )
        .await?;
        if !world.is_true(&parent_ids).await? {
            return Ok(Val::None);
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT COALESCE(MAX(id), 0) AS cursor FROM task_events WHERE task_id = ?"), Val::tuple([child_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let cursor = call(
            world,
            "builtins:int",
            Args::new([if !row.is_none() {
                item(world, &row, &text("cursor")).await?
            } else {
                Val::Int(0)
            }]),
        )
        .await?;
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([op(
                    world,
                    Op::Mul,
                    &text("?"),
                    &call(world, "builtins:len", Args::new([parent_ids.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("\n        INSERT OR IGNORE INTO kanban_notify_subs\n            (task_id, platform, chat_id, thread_id, user_id, user_id_alt,\n             chat_type, notifier_profile, delivery_mode, delivery_metadata,\n             created_at, last_event_id)\n        SELECT ?, platform, chat_id, thread_id, user_id, user_id_alt,\n               COALESCE(chat_type, 'dm'), notifier_profile,\n               COALESCE(delivery_mode, 'notify'), delivery_metadata, ?, ?\n          FROM kanban_notify_subs\n         WHERE task_id IN (");
shown_4 += &shown(world, &placeholders, ' ', "").await?;
shown_4.push_str(")\n        ");
Val::from(shown_4) }, Val::tuple({ let mut all_5 = Vec::new();
all_5.push(child_id.clone());
all_5.push(call(world, "builtins:int", Args::new([if !created_at.is_none() { created_at.clone() } else { call(world, "time:time", Args::default()).await? }])).await?);
all_5.push(cursor.clone());
all_5.extend(world.items(&parent_ids).await?);
all_5 })])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:get_task`
fn get_task(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                            text("SELECT * FROM tasks WHERE id = ?"),
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db:Task").await?,
                    "from_row",
                    Args::new([row.clone()]),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_db:list_tasks`
fn list_tasks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let assignee = locals.take("assignee");
        let status = locals.take("status");
        let tenant = locals.take("tenant");
        let session_id = locals.take("session_id");
        let include_archived = locals.take("include_archived");
        let limit = locals.take("limit");
        let mut order_by = locals.take("order_by");
        let workflow_template_id = locals.take("workflow_template_id");
        let current_step_key = locals.take("current_step_key");
        if !status.is_none()
            && (!contains(
                world,
                &world.look_up("hermes_cli.kanban_db:VALID_STATUSES").await?,
                &status,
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
                        shown_1.push_str("status must be one of ");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world
                                    .look_up("hermes_cli.kanban_db:VALID_STATUSES")
                                    .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut query = text("SELECT * FROM tasks WHERE 1=1");
        let params = list(vec![]);
        let mut each_2 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("assignee"),
                    call(
                        world,
                        "hermes_cli.kanban_db:_canonical_assignee",
                        Args::new([assignee.clone()]),
                    )
                    .await?,
                ]),
                Val::tuple([text("status"), status.clone()]),
                Val::tuple([text("tenant"), tenant.clone()]),
                Val::tuple([text("session_id"), session_id.clone()]),
                Val::tuple([text("workflow_template_id"), workflow_template_id.clone()]),
                Val::tuple([text("current_step_key"), current_step_key.clone()]),
            ]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let col = part_4;
            let val = part_5;
            if !val.is_none() {
                query = change(world, Op::Add, &query, &{
                    let mut shown_6 = String::new();
                    shown_6.push_str(" AND ");
                    shown_6 += &shown(world, &col, ' ', "").await?;
                    shown_6.push_str(" = ?");
                    Val::from(shown_6)
                })
                .await?;
                world
                    .call(&params, "append", Args::new([val.clone()]))
                    .await?;
            }
        }
        if !world.is_true(&include_archived).await?
            && (!equal(world, &status, &text("archived")).await?)
        {
            query = change(world, Op::Add, &query, &text(" AND status != 'archived'")).await?;
        }
        if !order_by.is_none() {
            order_by = world
                .call(
                    &world.call(&order_by, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if !contains(
                world,
                &world
                    .look_up("hermes_cli.kanban_db:VALID_SORT_ORDERS")
                    .await?,
                &order_by,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("order_by must be one of ");
                            shown_7 += &shown(
                                world,
                                &call(
                                    world,
                                    "builtins:sorted",
                                    Args::new([world
                                        .call(
                                            &world
                                                .look_up("hermes_cli.kanban_db:VALID_SORT_ORDERS")
                                                .await?,
                                            "keys",
                                            Args::default(),
                                        )
                                        .await?]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            query = change(world, Op::Add, &query, &{
                let mut shown_8 = String::new();
                shown_8.push_str(" ORDER BY ");
                shown_8 += &shown(
                    world,
                    &item(
                        world,
                        &world
                            .look_up("hermes_cli.kanban_db:VALID_SORT_ORDERS")
                            .await?,
                        &order_by,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_8)
            })
            .await?;
        } else {
            query = change(
                world,
                Op::Add,
                &query,
                &text(" ORDER BY priority DESC, created_at ASC"),
            )
            .await?;
        }
        if world.is_true(&limit).await? {
            query = change(world, Op::Add, &query, &{
                let mut shown_9 = String::new();
                shown_9.push_str(" LIMIT ");
                shown_9 += &shown(
                    world,
                    &call(world, "builtins:int", Args::new([limit.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_9)
            })
            .await?;
        }
        let rows = world
            .call(
                &world
                    .call(&conn, "execute", Args::new([query.clone(), params.clone()]))
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        Ok(list({
            let mut all_10 = Vec::new();
            let mut each_11 = Each::of(world, &rows).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let r = thing_12;
                all_10.push(
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:Task").await?,
                            "from_row",
                            Args::new([r.clone()]),
                        )
                        .await?,
                );
            }
            all_10
        }))
    })
}

/// `hermes_cli.kanban_db:assign_task`
fn assign_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut profile = locals.take("profile");
        profile = call(
            world,
            "hermes_cli.kanban_db:_canonical_assignee",
            Args::new([profile.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, claim_lock, assignee FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if !world.is_true(&row).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
if (!item(world, &row, &text("claim_lock")).await?.is_none()) && (equal(world, &item(world, &row, &text("status")).await?, &text("running")).await?) {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("cannot reassign ");
shown_3 += &shown(world, &task_id, ' ', "").await?;
shown_3.push_str(": currently running (claimed). Wait for completion or reclaim the stale lock first.");
Val::from(shown_3) }])).await?).await);
}
if !equal(world, &item(world, &row, &text("assignee")).await?, &profile).await? {
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET assignee = ?, consecutive_failures = 0, last_failure_error = NULL WHERE id = ?"), Val::tuple([profile.clone(), task_id.clone()])])).await?;
}
else {
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET assignee = ? WHERE id = ?"), Val::tuple([profile.clone(), task_id.clone()])])).await?;
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("assigned"), { let new_4 = NewDict::default();
new_4.put(text("assignee"), profile.clone());
new_4.put(text("from"), item(world, &row, &text("assignee")).await?);
new_4.done() }])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban_db:notify_task_updated",
            Args::new([
                conn.clone(),
                task_id.clone(),
                Val::tuple([text("assignee")]),
            ]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db:set_model_override`
fn set_model_override(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut model = locals.take("model");
        let mut provider = locals.take("provider");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db:_validate_model_override",
                Args::new([model.clone(), provider.clone()]),
            )
            .await?,
        )
        .await?;
        model = part_1;
        provider = part_2;
        call(
            world,
            "hermes_cli.kanban_db:_set_task_override",
            Args::new([
                conn.clone(),
                task_id.clone(),
                text("UPDATE tasks SET model_override = ?, provider_override = ? WHERE id = ?"),
                Val::tuple([model.clone(), provider.clone()]),
                text("model_override_set"),
                {
                    let new_3 = NewDict::default();
                    new_3.put(text("model"), model.clone());
                    new_3.put(text("provider"), provider.clone());
                    new_3.done()
                },
                Val::tuple([text("model_override"), text("provider_override")]),
            ])
            .with("archived_msg", text("cannot set model override")),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:_set_task_override`
fn set_task_override(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let event_kind = locals.take("event_kind");
        let payload = locals.take("payload");
        let changed_fields = locals.take("changed_fields");
        let archived_msg = locals.take("archived_msg");
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let status = call(
                world,
                "hermes_cli.kanban_db:_task_status",
                Args::new([conn.clone(), task_id.clone()]),
            )
            .await?;
            if status.is_none() {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            if equal(world, &status, &text("archived")).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3 += &shown(world, &archived_msg, ' ', "").await?;
                            shown_3.push_str(" on archived task ");
                            shown_3 += &shown(world, &task_id, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        sql.clone(),
                        Val::tuple({
                            let mut all_4 = Vec::new();
                            all_4.extend(world.items(&params).await?);
                            all_4.push(task_id.clone());
                            all_4
                        }),
                    ]),
                )
                .await?;
            call(
                world,
                "hermes_cli.kanban_db:_append_event",
                Args::new([
                    conn.clone(),
                    task_id.clone(),
                    event_kind.clone(),
                    payload.clone(),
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
        call(
            world,
            "hermes_cli.kanban_db:notify_task_updated",
            Args::new([conn.clone(), task_id.clone(), changed_fields.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db:set_reasoning_effort`
fn set_reasoning_effort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut effort = locals.take("effort");
        effort = call(
            world,
            "hermes_cli.kanban_db:normalize_reasoning_effort",
            Args::new([effort.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.kanban_db:_set_task_override",
            Args::new([
                conn.clone(),
                task_id.clone(),
                text("UPDATE tasks SET reasoning_effort = ? WHERE id = ?"),
                Val::tuple([effort.clone()]),
                text("reasoning_effort_set"),
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("reasoning_effort"), effort.clone());
                    new_1.done()
                },
                Val::tuple([text("reasoning_effort")]),
            ])
            .with("archived_msg", text("cannot set reasoning effort")),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:link_tasks`
fn link_tasks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parent_id = locals.take("parent_id");
        let child_id = locals.take("child_id");
        let expected_child_run_id = locals.take("expected_child_run_id");
        if equal(world, &parent_id, &child_id).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("a task cannot depend on itself")]),
                )
                .await?,
            )
            .await);
        }
        let mut gated = Val::Bool(false);
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let missing = call(world, "hermes_cli.kanban_db:_missing_task_ids", Args::new([conn.clone(), list(vec![parent_id.clone(), child_id.clone()])])).await?;
if world.is_true(&missing).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("unknown task(s): ");
shown_3 += &shown(world, &world.call(&text(", "), "join", Args::new([missing.clone()])).await?, ' ', "").await?;
Val::from(shown_3) }])).await?).await);
}
let child = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, current_run_id FROM tasks WHERE id = ?"), Val::tuple([child_id.clone()])])).await?, "fetchone", Args::default()).await?;
if (equal(world, &item(world, &child, &text("status")).await?, &text("running")).await?) && (expected_child_run_id.is_none() || (!equal(world, &item(world, &child, &text("current_run_id")).await?, &expected_child_run_id).await?)) {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("cannot link ");
shown_4 += &shown(world, &parent_id, ' ', "").await?;
shown_4.push_str(" -> ");
shown_4 += &shown(world, &child_id, ' ', "").await?;
shown_4.push_str(": child is already running");
Val::from(shown_4) }])).await?).await);
}
if world.is_true(&call(world, "hermes_cli.kanban_db:_would_cycle", Args::new([conn.clone(), parent_id.clone(), child_id.clone()])).await?).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("linking ");
shown_5 += &shown(world, &parent_id, ' ', "").await?;
shown_5.push_str(" -> ");
shown_5 += &shown(world, &child_id, ' ', "").await?;
shown_5.push_str(" would create a cycle");
Val::from(shown_5) }])).await?).await);
}
call(world, "hermes_cli.kanban_db:_link", Args::new([conn.clone(), parent_id.clone(), child_id.clone()])).await?;
if !contains(world, &Val::tuple([text("done"), text("archived")]), &call(world, "hermes_cli.kanban_db:_task_status", Args::new([conn.clone(), parent_id.clone()])).await?).await? {
let cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = 'todo' WHERE id = ? AND status = 'ready'"), Val::tuple([child_id.clone()])])).await?;
gated = Val::Bool(equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await?);
if world.is_true(&gated).await? {
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), child_id.clone(), text("dependency_wait"), { let new_6 = NewDict::default();
new_6.put(text("reason"), text("parent_not_done"));
new_6.put(text("demoted"), Val::Bool(true));
new_6.put(text("parent"), parent_id.clone());
new_6.done() }])).await?;
}
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), child_id.clone(), text("linked"), { let new_7 = NewDict::default();
new_7.put(text("parent"), parent_id.clone());
new_7.put(text("child"), child_id.clone());
new_7.done() }])).await?;
call(world, "hermes_cli.kanban_db:_inherit_notify_subs", Args::new([conn.clone(), child_id.clone(), Val::tuple([parent_id.clone()])])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(gated.clone())
    })
}

/// `hermes_cli.kanban_db:_would_cycle`
fn would_cycle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parent_id = locals.take("parent_id");
        let child_id = locals.take("child_id");
        let seen = call(world, "builtins:set", Args::default()).await?;
        let stack = list(vec![child_id.clone()]);
        while world.is_true(&stack).await? {
            let node = world.call(&stack, "pop", Args::default()).await?;
            if equal(world, &node, &parent_id).await? {
                return Ok(Val::Bool(true));
            }
            if contains(world, &seen, &node).await? {
                continue;
            }
            world.call(&seen, "add", Args::new([node.clone()])).await?;
            let rows = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT child_id FROM task_links WHERE parent_id = ?"),
                                Val::tuple([node.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &stack,
                    "extend",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &rows).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let r = thing_3;
                            all_1.push(item(world, &r, &text("child_id")).await?);
                        }
                        all_1
                    })]),
                )
                .await?;
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.kanban_db:unlink_tasks`
fn unlink_tasks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parent_id = locals.take("parent_id");
        let child_id = locals.take("child_id");
        let mut removed = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let cur = world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM task_links WHERE parent_id = ? AND child_id = ?"),
                        Val::tuple([parent_id.clone(), child_id.clone()]),
                    ]),
                )
                .await?;
            removed = Val::Bool(
                ordered(
                    world,
                    &world.get(&cur, "rowcount").await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            );
            if world.is_true(&removed).await? {
                call(
                    world,
                    "hermes_cli.kanban_db:_append_event",
                    Args::new([conn.clone(), child_id.clone(), text("unlinked"), {
                        let new_3 = NewDict::default();
                        new_3.put(text("parent"), parent_id.clone());
                        new_3.put(text("child"), child_id.clone());
                        new_3.done()
                    }]),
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
        if world.is_true(&removed).await? {
            call(
                world,
                "hermes_cli.kanban_db:recompute_ready",
                Args::new([conn.clone()]),
            )
            .await?;
        }
        Ok(removed.clone())
    })
}

/// `hermes_cli.kanban_db:_linked_ids`
fn linked_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let want = locals.take("want");
        let where_ = locals.take("where");
        let task_id = locals.take("task_id");
        let rows = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str("SELECT ");
                                shown_1 += &shown(world, &want, ' ', "").await?;
                                shown_1.push_str(" FROM task_links WHERE ");
                                shown_1 += &shown(world, &where_, ' ', "").await?;
                                shown_1.push_str(" = ? ORDER BY ");
                                shown_1 += &shown(world, &want, ' ', "").await?;
                                Val::from(shown_1)
                            },
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                all_2.push(item(world, &r, &want).await?);
            }
            all_2
        }))
    })
}

/// `hermes_cli.kanban_db:parent_ids`
fn parent_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        call(
            world,
            "hermes_cli.kanban_db:_linked_ids",
            Args::new([
                conn.clone(),
                text("parent_id"),
                text("child_id"),
                task_id.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:child_ids`
fn child_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        call(
            world,
            "hermes_cli.kanban_db:_linked_ids",
            Args::new([
                conn.clone(),
                text("child_id"),
                text("parent_id"),
                task_id.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:task_graph_contexts`
fn task_graph_contexts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_ids = locals.take("task_ids");
        let ordered_ids = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &task_ids).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let task_id = thing_3;
                            if !world.is_true(&task_id).await? {
                                continue;
                            }
                            all_1.push(
                                call(world, "builtins:str", Args::new([task_id.clone()])).await?,
                            );
                        }
                        all_1
                    })]),
                )
                .await?]),
        )
        .await?;
        let contexts = {
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &ordered_ids).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let task_id = thing_6;
                new_4.put(task_id.clone(), {
                    let new_7 = NewDict::default();
                    new_7.put(text("parents"), list(vec![]));
                    new_7.put(text("children"), list(vec![]));
                    new_7.done()
                });
            }
            new_4.done()
        };
        if !world.is_true(&ordered_ids).await? {
            return Ok(contexts.clone());
        }
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &ordered_ids).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let _unused = thing_10;
                        all_8.push(text("?"));
                    }
                    all_8
                })]),
            )
            .await?;
        let mut row = Val::None;
        let mut each_11 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("parents"), text("child_id"), text("parent_id")]),
                Val::tuple([text("children"), text("parent_id"), text("child_id")]),
            ]),
        )
        .await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14, part_15] = unpack(world, &thing_12).await?;
            let bucket = part_13;
            let own = part_14;
            let other = part_15;
            let mut each_16 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_18 = String::new();
shown_18.push_str("SELECT l.");
shown_18 += &shown(world, &own, ' ', "").await?;
shown_18.push_str(" AS owner_id, t.id, t.title, t.status FROM task_links l JOIN tasks t ON t.id = l.");
shown_18 += &shown(world, &other, ' ', "").await?;
shown_18.push_str(" WHERE l.");
shown_18 += &shown(world, &own, ' ', "").await?;
shown_18.push_str(" IN (");
shown_18 += &shown(world, &placeholders, ' ', "").await?;
shown_18.push_str(") ORDER BY l.");
shown_18 += &shown(world, &own, ' ', "").await?;
shown_18.push_str(", t.id");
Val::from(shown_18) }, call(world, "builtins:tuple", Args::new([ordered_ids.clone()])).await?])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                row = thing_17;
                world
                    .call(
                        &item(
                            world,
                            &item(
                                world,
                                &contexts,
                                &item(world, &row, &text("owner_id")).await?,
                            )
                            .await?,
                            &bucket,
                        )
                        .await?,
                        "append",
                        Args::new([{
                            let new_19 = NewDict::default();
                            new_19.put(text("id"), item(world, &row, &text("id")).await?);
                            new_19.put(text("title"), item(world, &row, &text("title")).await?);
                            new_19.put(text("status"), item(world, &row, &text("status")).await?);
                            new_19.done()
                        }]),
                    )
                    .await?;
            }
        }
        Ok(contexts.clone())
    })
}

/// `hermes_cli.kanban_db:task_graph_context`
fn task_graph_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        item(
            world,
            &call(
                world,
                "hermes_cli.kanban_db:task_graph_contexts",
                Args::new([conn.clone(), list(vec![task_id.clone()])]),
            )
            .await?,
            &task_id,
        )
        .await
    })
}

/// `hermes_cli.kanban_db:add_comment`
fn add_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let author = locals.take("author");
        let body = locals.take("body");
        if !world.is_true(&body).await?
            || !(world
                .is_true(&world.call(&body, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("comment body is required")]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&author).await?
            || !(world
                .is_true(&world.call(&author, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("comment author is required")]),
                )
                .await?,
            )
            .await);
        }
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]).with("allow_nested", Val::Bool(true)),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
call(world, "hermes_cli.kanban_db:_require_task", Args::new([conn.clone(), task_id.clone()])).await?;
let cur = world.call(&conn, "execute", Args::new([text("INSERT INTO task_comments (task_id, author, body, created_at) VALUES (?, ?, ?, ?)"), Val::tuple([task_id.clone(), world.call(&author, "strip", Args::default()).await?, world.call(&body, "strip", Args::default()).await?, now.clone()])])).await?;
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("commented"), { let new_3 = NewDict::default();
new_3.put(text("author"), author.clone());
new_3.put(text("len"), call(world, "builtins:len", Args::new([body.clone()])).await?);
new_3.done() }])).await?;
return Ok(Flow::Return(call(world, "builtins:int", Args::new([{ let first_4 = world.get(&cur, "lastrowid").await?;
if world.is_true(&first_4).await? { first_4 } else { Val::Int(0) } }])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_require_task`
fn require_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT 1 FROM tasks WHERE id = ?"),
                                    Val::tuple([task_id.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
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
                        shown_1.push_str("unknown task ");
                        shown_1 += &shown(world, &task_id, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_task_rows`
fn task_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let task_id = locals.take("task_id");
        let order = locals.take("order");
        world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str("SELECT * FROM ");
                                shown_1 += &shown(world, &table, ' ', "").await?;
                                shown_1.push_str(" WHERE task_id = ? ORDER BY ");
                                shown_1 += &shown(world, &order, ' ', "").await?;
                                Val::from(shown_1)
                            },
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.kanban_db:list_comments`
fn list_comments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db:_task_rows",
                    Args::new([
                        conn.clone(),
                        text("task_comments"),
                        task_id.clone(),
                        text("created_at ASC"),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:Comment").await?,
                            "from_row",
                            Args::new([r.clone()]),
                        )
                        .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.kanban_db:list_comments_after`
fn list_comments_after(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let after_id = locals.take("after_id");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, task_id, author, body, created_at FROM task_comments WHERE task_id = ? AND id > ? ORDER BY id ASC"), Val::tuple([task_id.clone(), call(world, "builtins:int", Args::new([after_id.clone()])).await?])])).await?, "fetchall", Args::default()).await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:Comment").await?,
                            "from_row",
                            Args::new([r.clone()]),
                        )
                        .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.kanban_db:_safe_attachment_name`
fn safe_attachment_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut name = world
            .call(
                &item(
                    world,
                    &world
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
                                    "replace",
                                    Args::new([text("\\"), text("/")]),
                                )
                                .await?,
                            "split",
                            Args::new([text("/")]),
                        )
                        .await?,
                    &Val::Int(-1),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        name = world
            .call(
                &world
                    .call(
                        &text(""),
                        "join",
                        Args::new([list({
                            let mut all_2 = Vec::new();
                            let mut each_3 = Each::of(world, &name).await?;
                            while let Some(thing_4) = each_3.next(world).await? {
                                let ch = thing_4;
                                if !(world
                                    .is_true(
                                        &world.call(&ch, "isprintable", Args::default()).await?,
                                    )
                                    .await?
                                    && (!contains(world, &text("\u{0}"), &ch).await?))
                                {
                                    continue;
                                }
                                all_2.push(ch.clone());
                            }
                            all_2
                        })]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        name = world
            .call(
                &world.call(&name, "lstrip", Args::new([text(".")])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&name).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid attachment filename")]),
                )
                .await?,
            )
            .await);
        }
        item(
            world,
            &name,
            &slice(world, Val::None, Val::Int(200), Val::None).await?,
        )
        .await
    })
}

/// `hermes_cli.kanban_db:_collision_free_path`
fn collision_free_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dest_dir = locals.take("dest_dir");
        let safe_name = locals.take("safe_name");
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&safe_name, "partition", Args::new([text(".")]))
                .await?,
        )
        .await?;
        let stem = part_1;
        let dot = part_2;
        let ext = part_3;
        let mut candidate = safe_name.clone();
        let mut n = Val::Int(1);
        while world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &dest_dir, &candidate).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            candidate = {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &stem, ' ', "").await?;
                shown_4.push_str(" (");
                shown_4 += &shown(world, &n, ' ', "").await?;
                shown_4.push_str(")");
                shown_4 += &shown(world, &dot, ' ', "").await?;
                shown_4 += &shown(world, &ext, ' ', "").await?;
                Val::from(shown_4)
            };
            n = change(world, Op::Add, &n, &Val::Int(1)).await?;
        }
        op(world, Op::Div, &dest_dir, &candidate).await
    })
}

/// `hermes_cli.kanban_db:store_attachment_bytes`
fn store_attachment_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let filename = locals.take("filename");
        let data = locals.take("data");
        let content_type = locals.take("content_type");
        let uploaded_by = locals.take("uploaded_by");
        let board = locals.take("board");
        let mut max_bytes = locals.take("max_bytes");
        if max_bytes.is_none() {
            max_bytes = world
                .look_up("hermes_cli.kanban_db:KANBAN_ATTACHMENT_MAX_BYTES")
                .await?;
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &max_bytes,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db:AttachmentTooLarge",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("attachment exceeds ");
                        shown_1 += &shown(
                            world,
                            &op(
                                world,
                                Op::Floor,
                                &max_bytes,
                                &op(world, Op::Mul, &Val::Int(1024), &Val::Int(1024)).await?,
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" MB limit");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let safe_name = call(
            world,
            "hermes_cli.kanban_db:_safe_attachment_name",
            Args::new([filename.clone()]),
        )
        .await?;
        let dest_dir = call(
            world,
            "hermes_cli.kanban_db:task_attachments_dir",
            Args::new([task_id.clone()]).with("board", board.clone()),
        )
        .await?;
        world
            .call(
                &dest_dir,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let dest_path = call(
            world,
            "hermes_cli.kanban_db:_collision_free_path",
            Args::new([dest_dir.clone(), safe_name.clone()]),
        )
        .await?;
        world
            .call(&dest_path, "write_bytes", Args::new([data.clone()]))
            .await?;
        let mut done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban_db:add_attachment",
                    Args::new([conn.clone(), task_id.clone()])
                        .with("filename", world.get(&dest_path, "name").await?)
                        .with(
                            "stored_path",
                            call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .call(&dest_path, "resolve", Args::default())
                                    .await?]),
                            )
                            .await?,
                        )
                        .with("content_type", content_type.clone())
                        .with(
                            "size",
                            call(world, "builtins:len", Args::new([data.clone()])).await?,
                        )
                        .with("uploaded_by", uploaded_by.clone()),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    let scope_4 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_4).await?;
                    let done_5 = block(async {
                        world
                            .call(
                                &dest_path,
                                "unlink",
                                Args::default().with("missing_ok", Val::Bool(true)),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_4, done_5).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Err(error_3.clone());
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

/// `hermes_cli.kanban_db:add_attachment`
fn add_attachment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let filename = locals.take("filename");
        let stored_path = locals.take("stored_path");
        let content_type = locals.take("content_type");
        let size = locals.take("size");
        let uploaded_by = locals.take("uploaded_by");
        if !world.is_true(&filename).await?
            || !(world
                .is_true(&world.call(&filename, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("attachment filename is required")]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&stored_path).await?
            || !(world
                .is_true(&world.call(&stored_path, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("attachment stored_path is required")]),
                )
                .await?,
            )
            .await);
        }
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
call(world, "hermes_cli.kanban_db:_require_task", Args::new([conn.clone(), task_id.clone()])).await?;
let cur = world.call(&conn, "execute", Args::new([text("INSERT INTO task_attachments (task_id, filename, stored_path, content_type, size, uploaded_by, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)"), Val::tuple([task_id.clone(), world.call(&filename, "strip", Args::default()).await?, stored_path.clone(), content_type.clone(), call(world, "builtins:int", Args::new([size.clone()])).await?, uploaded_by.clone(), now.clone()])])).await?;
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("attached"), { let new_3 = NewDict::default();
new_3.put(text("filename"), world.call(&filename, "strip", Args::default()).await?);
new_3.put(text("size"), call(world, "builtins:int", Args::new([size.clone()])).await?);
new_3.put(text("by"), uploaded_by.clone());
new_3.done() }])).await?;
return Ok(Flow::Return(call(world, "builtins:int", Args::new([{ let first_4 = world.get(&cur, "lastrowid").await?;
if world.is_true(&first_4).await? { first_4 } else { Val::Int(0) } }])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:list_attachments`
fn list_attachments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db:_task_rows",
                    Args::new([
                        conn.clone(),
                        text("task_attachments"),
                        task_id.clone(),
                        text("created_at ASC, id ASC"),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:Attachment").await?,
                            "from_row",
                            Args::new([r.clone()]),
                        )
                        .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.kanban_db:get_attachment`
fn get_attachment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attachment_id = locals.take("attachment_id");
        let r = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM task_attachments WHERE id = ?"),
                            Val::tuple([attachment_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if r.is_none() {
            Val::None
        } else {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db:Attachment").await?,
                    "from_row",
                    Args::new([r.clone()]),
                )
                .await?
        })
    })
}

/// `hermes_cli.kanban_db:delete_attachment`
fn delete_attachment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attachment_id = locals.take("attachment_id");
        let mut att = Val::None;
        let mut has_remaining_blob_reference = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
att = call(world, "hermes_cli.kanban_db:get_attachment", Args::new([conn.clone(), attachment_id.clone()])).await?;
if att.is_none() {
return Ok(Flow::Return(Val::None));
}
world.call(&conn, "execute", Args::new([text("DELETE FROM task_attachments WHERE id = ?"), Val::tuple([attachment_id.clone()])])).await?;
has_remaining_blob_reference = Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM task_attachments WHERE stored_path = ? LIMIT 1"), Val::tuple([world.get(&att, "stored_path").await?])])).await?, "fetchone", Args::default()).await?.is_none());
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), world.get(&att, "task_id").await?, text("attachment_removed"), { let new_3 = NewDict::default();
new_3.put(text("filename"), world.get(&att, "filename").await?);
new_3.done() }])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&has_remaining_blob_reference).await? {
            let scope_4 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                let p = call(
                    world,
                    "hermes_cli.kanban_db:Path",
                    Args::new([world.get(&att, "stored_path").await?]),
                )
                .await?;
                if world
                    .is_true(&world.call(&p, "is_file", Args::default()).await?)
                    .await?
                {
                    world.call(&p, "unlink", Args::default()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(att.clone())
    })
}

/// `hermes_cli.kanban_db:list_events`
fn list_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db:_task_rows",
                    Args::new([
                        conn.clone(),
                        text("task_events"),
                        task_id.clone(),
                        text("created_at ASC, id ASC"),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:Event").await?,
                            "from_row",
                            Args::new([r.clone()]),
                        )
                        .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.kanban_db:_insert_comment`
fn insert_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let author = locals.take("author");
        let body = locals.take("body");
        let created_at = locals.take("created_at");
        world.call(&conn, "execute", Args::new([text("INSERT INTO task_comments (task_id, author, body, created_at) VALUES (?, ?, ?, ?)"), Val::tuple([task_id.clone(), author.clone(), body.clone(), created_at.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_append_event`
fn append_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let kind = locals.take("kind");
        let payload = locals.take("payload");
        let run_id = locals.take("run_id");
        world.call(&conn, "execute", Args::new([text("INSERT INTO task_events (task_id, run_id, kind, payload, created_at) VALUES (?, ?, ?, ?, ?)"), Val::tuple([task_id.clone(), run_id.clone(), kind.clone(), call(world, "hermes_cli.kanban_db:_json_or_null", Args::new([payload.clone()])).await?, call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_end_run`
fn end_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let outcome = locals.take("outcome");
        let summary = locals.take("summary");
        let error = locals.take("error");
        let metadata = locals.take("metadata");
        let status = locals.take("status");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let run_id = call(
            world,
            "hermes_cli.kanban_db:_current_run_id",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if run_id.is_none() {
            return Ok(Val::None);
        }
        world.call(&conn, "execute", Args::new([text("\n        UPDATE task_runs\n           SET status        = ?,\n               outcome       = ?,\n               summary       = ?,\n               error         = ?,\n               metadata      = ?,\n               ended_at      = ?,\n               claim_expires = NULL\n         WHERE id = ?\n           AND ended_at IS NULL\n        "), Val::tuple([{ let first_1 = status.clone();
if world.is_true(&first_1).await? { first_1 } else { outcome.clone() } }, outcome.clone(), summary.clone(), error.clone(), call(world, "hermes_cli.kanban_db:_json_or_null", Args::new([metadata.clone()])).await?, now.clone(), run_id.clone()])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE tasks SET current_run_id = NULL WHERE id = ?"),
                    Val::tuple([task_id.clone()]),
                ]),
            )
            .await?;
        Ok(run_id.clone())
    })
}

/// `hermes_cli.kanban_db:_first_line`
fn first_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let limit = locals.take("limit");
        let lines = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = text_.clone();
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
                "splitlines",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&lines).await? {
            item(
                world,
                &item(world, &lines, &Val::Int(0)).await?,
                &slice(world, Val::None, limit.clone(), Val::None).await?,
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.kanban_db:_opt_int`
fn opt_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(if !value.is_none() {
            call(world, "builtins:int", Args::new([value.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_db:_json_or_null`
fn json_or_null(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let obj = locals.take("obj");
        Ok(if world.is_true(&obj).await? {
            call(
                world,
                "json:dumps",
                Args::new([obj.clone()]).with("ensure_ascii", Val::Bool(false)),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_db:_task_status`
fn task_status(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                            text("SELECT status FROM tasks WHERE id = ?"),
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &text("status")).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_db:_current_run_id`
fn current_run_id(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                            text("SELECT current_run_id FROM tasks WHERE id = ?"),
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(
            if world.is_true(&row).await?
                && world
                    .is_true(&item(world, &row, &text("current_run_id")).await?)
                    .await?
            {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("current_run_id")).await?]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.kanban_db:_end_or_synthesize_run`
fn end_or_synthesize_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let outcome = locals.take("outcome");
        let status = locals.take("status");
        let summary = locals.take("summary");
        let metadata = locals.take("metadata");
        let synthesize = locals.take("synthesize");
        let profile = locals.take("profile");
        let mut run_id = call(
            world,
            "hermes_cli.kanban_db:_end_run",
            Args::new([conn.clone(), task_id.clone()])
                .with("outcome", outcome.clone())
                .with("status", status.clone())
                .with("summary", summary.clone())
                .with("metadata", metadata.clone()),
        )
        .await?;
        if run_id.is_none() && world.is_true(&synthesize).await? {
            run_id = call(
                world,
                "hermes_cli.kanban_db:_synthesize_ended_run",
                Args::new([conn.clone(), task_id.clone()])
                    .with("outcome", outcome.clone())
                    .with("summary", summary.clone())
                    .with("metadata", metadata.clone())
                    .with("profile", profile.clone()),
            )
            .await?;
        }
        Ok(run_id.clone())
    })
}

/// `hermes_cli.kanban_db:_synthesize_ended_run`
fn synthesize_ended_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let outcome = locals.take("outcome");
        let summary = locals.take("summary");
        let error = locals.take("error");
        let metadata = locals.take("metadata");
        let mut profile = locals.take("profile");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let trow = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT assignee, current_step_key FROM tasks WHERE id = ?"),
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if is_same(
            &profile,
            &world.look_up("hermes_cli.kanban_db:_UNSET").await?,
        ) {
            profile = if world.is_true(&trow).await? {
                item(world, &trow, &text("assignee")).await?
            } else {
                Val::None
            };
        }
        let step_key = if world.is_true(&trow).await? {
            item(world, &trow, &text("current_step_key")).await?
        } else {
            Val::None
        };
        let cur = world.call(&conn, "execute", Args::new([text("\n        INSERT INTO task_runs (\n            task_id, profile, step_key,\n            status, outcome,\n            summary, error, metadata,\n            started_at, ended_at\n        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)\n        "), Val::tuple([task_id.clone(), profile.clone(), step_key.clone(), outcome.clone(), outcome.clone(), summary.clone(), error.clone(), call(world, "hermes_cli.kanban_db:_json_or_null", Args::new([metadata.clone()])).await?, now.clone(), now.clone()])])).await?;
        call(
            world,
            "builtins:int",
            Args::new([{
                let first_1 = world.get(&cur, "lastrowid").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:_has_sticky_block`
fn has_sticky_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT kind FROM task_events WHERE task_id = ? AND kind IN ('blocked', 'unblocked') ORDER BY id DESC LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if world.is_true(&row).await?
            && (equal(
                world,
                &item(world, &row, &text("kind")).await?,
                &text("blocked"),
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let trip = world.call(&world.call(&conn, "execute", Args::new([text("SELECT payload FROM task_events WHERE task_id = ? AND kind = 'gave_up' AND id > COALESCE(  (SELECT MAX(id) FROM task_events WHERE task_id = ? AND kind = 'unblocked'), 0) ORDER BY id DESC LIMIT 1"), Val::tuple([task_id.clone(), task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([trip.clone()])).await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "hermes_cli.kanban_db:_json_dict",
                                Args::new([item(world, &trip, &text("payload")).await?]),
                            )
                            .await?,
                            "get",
                            Args::new([text("sticky")]),
                        )
                        .await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.kanban_db:_latest_event`
fn latest_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let kind = locals.take("kind");
        let run_id = locals.take("run_id");
        let mut sql = text("SELECT payload FROM task_events WHERE task_id = ? AND kind = ?");
        let mut params = Val::tuple([task_id.clone(), kind.clone()]);
        if !run_id.is_none() {
            sql = change(world, Op::Add, &sql, &text(" AND run_id = ?")).await?;
            params = Val::tuple({
                let mut all_1 = Vec::new();
                all_1.extend(world.items(&params).await?);
                all_1.push(call(world, "builtins:int", Args::new([run_id.clone()])).await?);
                all_1
            });
        }
        world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            op(world, Op::Add, &sql, &text(" ORDER BY id DESC LIMIT 1")).await?,
                            params.clone(),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.kanban_db:_resume_status_from_events`
fn resume_status_from_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT payload FROM task_events WHERE task_id = ? AND kind IN ('blocked', 'block_loop_detected', 'dependency_wait', 'gave_up', 'unblocked', 'changes_requested', 'review_reopened', 'status', 'reclaimed', 'stale', 'timed_out', 'crashed', 'spawn_failed', 'rate_limited') ORDER BY id DESC LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let payload = call(
            world,
            "hermes_cli.kanban_db:_json_dict",
            Args::new([call(
                world,
                "hermes_cli.kanban_db:_row_get",
                Args::new([row.clone(), text("payload")]),
            )
            .await?]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("resume_status"),
                text("retry_status"),
                text("source_status"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if equal(
                world,
                &world
                    .call(&payload, "get", Args::new([key.clone()]))
                    .await?,
                &text("review"),
            )
            .await?
            {
                return Ok(text("review"));
            }
        }
        Ok(text("ready"))
    })
}

/// `hermes_cli.kanban_db:recompute_ready`
fn recompute_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut failure_limit = locals.take("failure_limit");
        if failure_limit.is_none() {
            failure_limit = world
                .look_up("hermes_cli.kanban_db:DEFAULT_FAILURE_LIMIT")
                .await?;
        }
        let mut promoted = Val::Int(0);
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
promoted = change(world, Op::Add, &promoted, &call(world, "hermes_cli.kanban_db:wake_due_scheduled", Args::new([conn.clone(), call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await?])).await?).await?;
let todo_rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, status, consecutive_failures, max_retries FROM tasks WHERE status IN ('todo', 'blocked')")])).await?, "fetchall", Args::default()).await?;
let mut resume_status = Val::None;
let mut failures = Val::None;
let mut task_limit = Val::None;
let mut effective_limit = Val::None;
let mut each_3 = Each::of(world, &todo_rows).await?;
while let Some(thing_4) = each_3.next(world).await? {
let row = thing_4;
let task_id = item(world, &row, &text("id")).await?;
let cur_status = item(world, &row, &text("status")).await?;
if (equal(world, &cur_status, &text("blocked")).await?) && world.is_true(&call(world, "hermes_cli.kanban_db:_has_sticky_block", Args::new([conn.clone(), task_id.clone()])).await?).await? {
continue;
}
let parents = world.call(&world.call(&conn, "execute", Args::new([text("SELECT t.status FROM tasks t JOIN task_links l ON l.parent_id = t.id WHERE l.child_id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchall", Args::default()).await?;
if { let mut found_7 = true;
let mut each_9 = Each::of(world, &parents).await?;
'search_8: while let Some(thing_10) = each_9.next(world).await? {
let p = thing_10;
if !(contains(world, &Val::tuple([text("done"), text("archived")]), &item(world, &p, &text("status")).await?).await?) {
found_7 = false;
break 'search_8;
}
}
found_7 } {
resume_status = call(world, "hermes_cli.kanban_db:_resume_status_from_events", Args::new([conn.clone(), task_id.clone()])).await?;
if equal(world, &cur_status, &text("blocked")).await? {
failures = call(world, "builtins:int", Args::new([{ let first_5 = item(world, &row, &text("consecutive_failures")).await?;
if world.is_true(&first_5).await? { first_5 } else { Val::Int(0) } }])).await?;
task_limit = item(world, &row, &text("max_retries")).await?;
effective_limit = if !task_limit.is_none() { call(world, "builtins:int", Args::new([task_limit.clone()])).await? } else { call(world, "builtins:int", Args::new([failure_limit.clone()])).await? };
if ordered(world, &failures, &effective_limit, std::cmp::Ordering::is_ge).await? {
continue;
}
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ? WHERE id = ? AND status = 'blocked'"), Val::tuple([resume_status.clone(), task_id.clone()])])).await?;
}
else {
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ? WHERE id = ? AND status = 'todo'"), Val::tuple([resume_status.clone(), task_id.clone()])])).await?;
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("promoted"), if !equal(world, &resume_status, &text("ready")).await? { { let new_6 = NewDict::default();
new_6.put(text("status"), resume_status.clone());
new_6.done() } } else { Val::None }])).await?;
promoted = change(world, Op::Add, &promoted, &Val::Int(1)).await?;
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(promoted.clone())
    })
}

/// `hermes_cli.kanban_db:_parents_satisfied`
fn parents_satisfied(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        Ok(Val::Bool(world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM task_links l JOIN tasks p ON p.id = l.parent_id WHERE l.child_id = ? AND p.status NOT IN ('done', 'archived') LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?.is_none()))
    })
}

/// `hermes_cli.kanban_db:unsatisfied_parents`
fn unsatisfied_parents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT p.id, p.status FROM task_links l JOIN tasks p ON p.id = l.parent_id WHERE l.child_id = ? AND p.status NOT IN ('done', 'archived') ORDER BY p.id"), Val::tuple([task_id.clone()])])).await?, "fetchall", Args::default()).await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(Val::tuple([
                    item(world, &row, &text("id")).await?,
                    item(world, &row, &text("status")).await?,
                ]));
            }
            all_1
        }))
    })
}

/// `hermes_cli.kanban_db:_claim_and_open_run`
fn claim_and_open_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let source_status = locals.take("source_status");
        let lock = locals.take("lock");
        let expires = locals.take("expires");
        let now = locals.take("now");
        let event_extra = locals.take("event_extra");
        let expect_assignee = locals.take("expect_assignee");
        let cur = world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("\n        UPDATE tasks\n           SET status        = 'running',\n               claim_lock    = ?,\n               claim_expires = ?,\n               started_at    = COALESCE(started_at, ?)\n         WHERE id = ?\n           AND status = '");
shown_1 += &shown(world, &source_status, ' ', "").await?;
shown_1.push_str("'\n           AND claim_lock IS NULL AND (? IS NULL OR assignee = ?)\n        ");
Val::from(shown_1) }, Val::tuple([lock.clone(), expires.clone(), now.clone(), task_id.clone(), expect_assignee.clone(), expect_assignee.clone()])])).await?;
        if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
            return Ok(Val::None);
        }
        let trow = world.call(&world.call(&conn, "execute", Args::new([text("SELECT assignee, max_runtime_seconds, current_step_key FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let run_cur = world.call(&conn, "execute", Args::new([text("\n        INSERT INTO task_runs (\n            task_id, profile, step_key, status,\n            claim_lock, claim_expires, max_runtime_seconds,\n            started_at\n        ) VALUES (?, ?, ?, 'running', ?, ?, ?, ?)\n        "), Val::tuple([task_id.clone(), if world.is_true(&trow).await? { item(world, &trow, &text("assignee")).await? } else { Val::None }, if world.is_true(&trow).await? { item(world, &trow, &text("current_step_key")).await? } else { Val::None }, lock.clone(), expires.clone(), if world.is_true(&trow).await? { item(world, &trow, &text("max_runtime_seconds")).await? } else { Val::None }, now.clone()])])).await?;
        let run_id = world.get(&run_cur, "lastrowid").await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE tasks SET current_run_id = ? WHERE id = ?"),
                    Val::tuple([run_id.clone(), task_id.clone()]),
                ]),
            )
            .await?;
        call(
            world,
            "hermes_cli.kanban_db:_append_event",
            Args::new([conn.clone(), task_id.clone(), text("claimed"), {
                let new_2 = NewDict::default();
                new_2.put(text("lock"), lock.clone());
                new_2.put(text("expires"), expires.clone());
                new_2.put(text("run_id"), run_id.clone());
                new_2
                    .all(
                        &{
                            let first_3 = event_extra.clone();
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
            }])
            .with("run_id", run_id.clone()),
        )
        .await?;
        Ok(run_id.clone())
    })
}

/// `hermes_cli.kanban_db:claim_task`
fn claim_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let ttl_seconds = locals.take("ttl_seconds");
        let claimer = locals.take("claimer");
        let expect_assignee = locals.take("expect_assignee");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let lock = {
            let first_1 = claimer.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "hermes_cli.kanban_db:_claimer_id", Args::default()).await?
            }
        };
        let expires = op(
            world,
            Op::Add,
            &now,
            &call(
                world,
                "hermes_cli.kanban_db:_resolve_claim_ttl_seconds",
                Args::new([ttl_seconds.clone()]),
            )
            .await?,
        )
        .await?;
        let mut run_id = Val::None;
        let mut claimed = Val::None;
        let scope_2 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
if !(world.is_true(&call(world, "hermes_cli.kanban_db:_parents_satisfied", Args::new([conn.clone(), task_id.clone()])).await?).await?) {
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = 'todo' WHERE id = ? AND status = 'ready'"), Val::tuple([task_id.clone()])])).await?;
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("claim_rejected"), { let new_4 = NewDict::default();
new_4.put(text("reason"), text("parents_not_done"));
new_4.done() }])).await?;
return Ok(Flow::Return(Val::None));
}
call(world, "hermes_cli.kanban_db:_reclaim_dangling_run", Args::new([conn.clone(), task_id.clone()]).with("statuses", Val::tuple([text("ready")])).with("now", now.clone()).with("note", text("invariant recovery on re-claim"))).await?;
run_id = call(world, "hermes_cli.kanban_db:_claim_and_open_run", Args::new([conn.clone(), task_id.clone(), text("ready"), lock.clone(), expires.clone(), now.clone()]).with("expect_assignee", expect_assignee.clone())).await?;
if run_id.is_none() {
return Ok(Flow::Return(Val::None));
}
claimed = call(world, "hermes_cli.kanban_db:get_task", Args::new([conn.clone(), task_id.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban_db:_fire_task_hook",
            Args::new([
                text("kanban_task_claimed"),
                claimed.clone(),
                task_id.clone(),
                run_id.clone(),
            ]),
        )
        .await?;
        Ok(claimed.clone())
    })
}

/// `hermes_cli.kanban_db:claim_review_task`
fn claim_review_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let ttl_seconds = locals.take("ttl_seconds");
        let claimer = locals.take("claimer");
        let expect_assignee = locals.take("expect_assignee");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let lock = {
            let first_1 = claimer.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "hermes_cli.kanban_db:_claimer_id", Args::default()).await?
            }
        };
        let expires = op(
            world,
            Op::Add,
            &now,
            &call(
                world,
                "hermes_cli.kanban_db:_resolve_claim_ttl_seconds",
                Args::new([ttl_seconds.clone()]),
            )
            .await?,
        )
        .await?;
        let scope_2 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
if !(world.is_true(&call(world, "hermes_cli.kanban_db:_parents_satisfied", Args::new([conn.clone(), task_id.clone()])).await?).await?) {
let demoted = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = 'todo' WHERE id = ? AND status = 'review' AND claim_lock IS NULL"), Val::tuple([task_id.clone()])])).await?;
if equal(world, &world.get(&demoted, "rowcount").await?, &Val::Int(1)).await? {
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("dependency_wait"), { let new_4 = NewDict::default();
new_4.put(text("reason"), text("parent_reopened"));
new_4.put(text("source_status"), text("review"));
new_4.done() }])).await?;
}
return Ok(Flow::Return(Val::None));
}
let run_id = call(world, "hermes_cli.kanban_db:_claim_and_open_run", Args::new([conn.clone(), task_id.clone(), text("review"), lock.clone(), expires.clone(), now.clone()]).with("event_extra", { let new_5 = NewDict::default();
new_5.put(text("source_status"), text("review"));
new_5.done() }).with("expect_assignee", expect_assignee.clone())).await?;
if run_id.is_none() {
return Ok(Flow::Return(Val::None));
}
return Ok(Flow::Return(call(world, "hermes_cli.kanban_db:get_task", Args::new([conn.clone(), task_id.clone()])).await?));
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_retry_status_for_run`
fn retry_status_for_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut run_id = locals.take("run_id");
        if run_id.is_none() {
            run_id = call(
                world,
                "hermes_cli.kanban_db:_current_run_id",
                Args::new([conn.clone(), task_id.clone()]),
            )
            .await?;
        }
        if run_id.is_none() {
            return Ok(text("ready"));
        }
        let event = call(
            world,
            "hermes_cli.kanban_db:_latest_event",
            Args::new([
                conn.clone(),
                task_id.clone(),
                text("claimed"),
                run_id.clone(),
            ]),
        )
        .await?;
        let payload = call(
            world,
            "hermes_cli.kanban_db:_json_dict",
            Args::new([call(
                world,
                "hermes_cli.kanban_db:_row_get",
                Args::new([event.clone(), text("payload")]),
            )
            .await?]),
        )
        .await?;
        Ok(
            if equal(
                world,
                &world
                    .call(&payload, "get", Args::new([text("source_status")]))
                    .await?,
                &text("review"),
            )
            .await?
            {
                text("review")
            } else {
                text("ready")
            },
        )
    })
}

/// `hermes_cli.kanban_db:goal_run_status`
fn goal_run_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let expected_run_id = locals.take("expected_run_id");
        let task = call(
            world,
            "hermes_cli.kanban_db:get_task",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if task.is_none() {
            return Ok(Val::None);
        }
        if !expected_run_id.is_none() {
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT outcome FROM task_runs WHERE id = ? AND task_id = ?"),
                                Val::tuple([
                                    call(
                                        world,
                                        "builtins:int",
                                        Args::new([expected_run_id.clone()]),
                                    )
                                    .await?,
                                    task_id.clone(),
                                ]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            let outcome = if world.is_true(&row).await?
                && (!item(world, &row, &text("outcome")).await?.is_none())
            {
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("outcome")).await?]),
                )
                .await?
            } else {
                Val::None
            };
            let terminal_status = world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db:_RUN_OUTCOME_TERMINAL_STATUS")
                        .await?,
                    "get",
                    Args::new([outcome.clone()]),
                )
                .await?;
            if !terminal_status.is_none() {
                return Ok(terminal_status.clone());
            }
            if !outcome.is_none()
                || (!equal(
                    world,
                    &world.get(&task, "current_run_id").await?,
                    &call(world, "builtins:int", Args::new([expected_run_id.clone()])).await?,
                )
                .await?)
            {
                return Ok(text("superseded"));
            }
        }
        if contains(
            world,
            &set(world, vec![text("ready"), text("todo")]).await?,
            &world.get(&task, "status").await?,
        )
        .await?
        {
            let event = world.call(&world.call(&conn, "execute", Args::new([text("SELECT kind FROM task_events WHERE task_id = ? ORDER BY id DESC LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if world.is_true(&event).await?
                && (equal(
                    world,
                    &item(world, &event, &text("kind")).await?,
                    &text("changes_requested"),
                )
                .await?)
            {
                return Ok(text("changes_requested"));
            }
        }
        world.get(&task, "status").await
    })
}

/// `hermes_cli.kanban_db:heartbeat_claim`
fn heartbeat_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let ttl_seconds = locals.take("ttl_seconds");
        let claimer = locals.take("claimer");
        let expires = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:int",
                Args::new([call(world, "time:time", Args::default()).await?]),
            )
            .await?,
            &call(
                world,
                "hermes_cli.kanban_db:_resolve_claim_ttl_seconds",
                Args::new([ttl_seconds.clone()]),
            )
            .await?,
        )
        .await?;
        let lock = {
            let first_1 = claimer.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "hermes_cli.kanban_db:_claimer_id", Args::default()).await?
            }
        };
        let scope_2 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
let cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET claim_expires = ? WHERE id = ? AND status = 'running' AND claim_lock = ?"), Val::tuple([expires.clone(), task_id.clone(), lock.clone()])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "hermes_cli.kanban_db:_extend_run_claim", Args::new([conn.clone(), task_id.clone(), expires.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_extend_run_claim`
fn extend_run_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let expires = locals.take("expires");
        let run_id = call(
            world,
            "hermes_cli.kanban_db:_current_run_id",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if !run_id.is_none() {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE task_runs SET claim_expires = ? WHERE id = ?"),
                        Val::tuple([expires.clone(), run_id.clone()]),
                    ]),
                )
                .await?;
        }
        Ok(run_id.clone())
    })
}

/// `hermes_cli.kanban_db:release_stale_claims`
fn release_stale_claims(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let signal_fn = locals.take("signal_fn");
        let failure_limit = locals.take("failure_limit");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let mut reclaimed = Val::Int(0);
        let host_prefix = call(world, "hermes_cli.kanban_db:_host_prefix", Args::default()).await?;
        let stale = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, claim_lock, worker_pid, worker_started_at, claim_expires, last_heartbeat_at,        assignee FROM tasks WHERE status = 'running' AND claim_expires IS NOT NULL   AND claim_expires < ?"), Val::tuple([now.clone()])])).await?, "fetchall", Args::default()).await?;
        let owner_reclaim_blocked = world
            .look_up("hermes_cli.kanban_owner_recovery:owner_reclaim_blocked")
            .await?;
        let owner_reclaim_blocked_after_kill = world
            .look_up("hermes_cli.kanban_owner_recovery:owner_reclaim_blocked_after_kill")
            .await?;
        let reclaim_error = world
            .look_up("hermes_cli.kanban_owner_recovery:reclaim_error")
            .await?;
        let mut retry_status = Val::None;
        let mut error = Val::None;
        let mut cur = Val::None;
        let mut run_id = Val::None;
        let mut each_1 = Each::of(world, &stale).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            if world
                .is_true(
                    &world
                        .call(
                            &owner_reclaim_blocked,
                            "__call__",
                            Args::new([conn.clone(), item(world, &row, &text("id")).await?]),
                        )
                        .await?,
                )
                .await?
            {
                continue;
            }
            let host_local = world
                .call(
                    &{
                        let first_3 = item(world, &row, &text("claim_lock")).await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    },
                    "startswith",
                    Args::new([host_prefix.clone()]),
                )
                .await?;
            let hb = call(
                world,
                "hermes_cli.kanban_db:_to_epoch",
                Args::new([item(world, &row, &text("last_heartbeat_at")).await?]),
            )
            .await?;
            let heartbeat_stale = Val::Bool(
                !hb.is_none()
                    && (ordered(
                        world,
                        &op(world, Op::Sub, &now, &hb).await?,
                        &world
                            .look_up(
                                "hermes_cli.kanban_db:DEFAULT_CLAIM_HEARTBEAT_MAX_STALE_SECONDS",
                            )
                            .await?,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?),
            );
            let started_at = call(
                world,
                "hermes_cli.kanban_db:_row_get",
                Args::new([row.clone(), text("worker_started_at")]),
            )
            .await?;
            if world.is_true(&host_local).await?
                && world
                    .is_true(&item(world, &row, &text("worker_pid")).await?)
                    .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db:_worker_alive",
                            Args::new([
                                item(world, &row, &text("worker_pid")).await?,
                                started_at.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?
                && !world.is_true(&heartbeat_stale).await?
            {
                call(
                    world,
                    "hermes_cli.kanban_db:_extend_live_stale_claim",
                    Args::new([conn.clone(), row.clone(), now.clone()]),
                )
                .await?;
                continue;
            }
            let termination = call(
                world,
                "hermes_cli.kanban_db:_terminate_reclaimed_worker",
                Args::new([
                    item(world, &row, &text("worker_pid")).await?,
                    item(world, &row, &text("claim_lock")).await?,
                ])
                .with("signal_fn", signal_fn.clone())
                .with("started_at", started_at.clone()),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db:_worker_survived_termination",
                        Args::new([termination.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.kanban_db:_defer_reclaim_for_live_worker",
                    Args::new([
                        conn.clone(),
                        item(world, &row, &text("id")).await?,
                        item(world, &row, &text("claim_lock")).await?,
                        now.clone(),
                        termination.clone(),
                    ])
                    .with("reason", text("ttl_expired_worker_alive")),
                )
                .await?;
                continue;
            }
            let scope_4 = call(
                world,
                "hermes_cli.kanban_db:write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
if world.is_true(&world.call(&owner_reclaim_blocked_after_kill, "__call__", Args::new([conn.clone(), item(world, &row, &text("id")).await?]).with("signalled", call(world, "builtins:bool", Args::new([world.call(&termination, "get", Args::new([text("termination_attempted")])).await?])).await?)).await?).await? {
return Ok(Flow::Continue);
}
let [part_6, part_7] = unpack(world, &Val::tuple([call(world, "hermes_cli.kanban_db:_retry_status_for_run", Args::new([conn.clone(), item(world, &row, &text("id")).await?])).await?, world.call(&reclaim_error, "__call__", Args::new([conn.clone(), item(world, &row, &text("id")).await?, item(world, &row, &text("claim_lock")).await?])).await?])).await?;
retry_status = part_6;
error = part_7;
cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ?, claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL WHERE id = ? AND status = 'running' AND claim_lock IS ? AND claim_expires IS NOT NULL AND claim_expires < ? AND worker_pid IS ?"), Val::tuple([retry_status.clone(), item(world, &row, &text("id")).await?, item(world, &row, &text("claim_lock")).await?, now.clone(), item(world, &row, &text("worker_pid")).await?])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Continue);
}
run_id = call(world, "hermes_cli.kanban_db:_record_reclaim", Args::new([conn.clone(), item(world, &row, &text("id")).await?, termination.clone()]).with("error", error.clone()).with("payload", { let new_8 = NewDict::default();
new_8.put(text("stale_lock"), item(world, &row, &text("claim_lock")).await?);
new_8.put(text("worker_pid"), call(world, "hermes_cli.kanban_db:_opt_int", Args::new([item(world, &row, &text("worker_pid")).await?])).await?);
new_8.put(text("claim_expires"), call(world, "hermes_cli.kanban_db:_to_epoch", Args::new([item(world, &row, &text("claim_expires")).await?])).await?);
new_8.put(text("last_heartbeat_at"), hb.clone());
new_8.put(text("now"), now.clone());
new_8.put(text("host_local"), host_local.clone());
new_8.put(text("heartbeat_stale"), call(world, "builtins:bool", Args::new([heartbeat_stale.clone()])).await?);
new_8.put(text("retry_status"), retry_status.clone());
new_8.done() })).await?;
reclaimed = change(world, Op::Add, &reclaimed, &Val::Int(1)).await?;
Ok(Flow::Next)
}).await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            call(
                world,
                "hermes_cli.kanban_db:_record_task_failure",
                Args::new([
                    conn.clone(),
                    item(world, &row, &text("id")).await?,
                    error.clone(),
                ])
                .with("outcome", text("reclaimed"))
                .with("failure_limit", failure_limit.clone())
                .with("release_claim", Val::Bool(false))
                .with("end_run", Val::Bool(false))
                .with("event_payload_extra", {
                    let new_9 = NewDict::default();
                    new_9.put(
                        text("worker_pid"),
                        call(
                            world,
                            "hermes_cli.kanban_db:_opt_int",
                            Args::new([item(world, &row, &text("worker_pid")).await?]),
                        )
                        .await?,
                    );
                    new_9.put(text("retry_status"), retry_status.clone());
                    new_9.done()
                }),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db:_kanban_observer_consumed",
                        Args::new([text("on_kanban_worker_stale_claim")]),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.kanban_db:_fire_kanban_lifecycle_hook",
                    Args::new([
                        text("on_kanban_worker_stale_claim"),
                        item(world, &row, &text("id")).await?,
                    ])
                    .with(
                        "board",
                        call(
                            world,
                            "hermes_cli.kanban_db:get_current_board",
                            Args::default(),
                        )
                        .await?,
                    )
                    .with("assignee", item(world, &row, &text("assignee")).await?)
                    .with("run_id", run_id.clone())
                    .with(
                        "worker_pid",
                        call(
                            world,
                            "hermes_cli.kanban_db:_opt_int",
                            Args::new([item(world, &row, &text("worker_pid")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "heartbeat_stale",
                        call(world, "builtins:bool", Args::new([heartbeat_stale.clone()])).await?,
                    )
                    .with("retry_status", retry_status.clone()),
                )
                .await?;
            }
        }
        Ok(reclaimed.clone())
    })
}

/// `hermes_cli.kanban_db:_record_reclaim`
fn record_reclaim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let termination = locals.take("termination");
        let error = locals.take("error");
        let payload = locals.take("payload");
        let run_id = call(
            world,
            "hermes_cli.kanban_db:_end_run",
            Args::new([conn.clone(), task_id.clone()])
                .with("outcome", text("reclaimed"))
                .with("status", text("reclaimed"))
                .with("error", error.clone())
                .with("metadata", termination.clone()),
        )
        .await?;
        world
            .call(&payload, "update", Args::new([termination.clone()]))
            .await?;
        call(
            world,
            "hermes_cli.kanban_db:_append_event",
            Args::new([
                conn.clone(),
                task_id.clone(),
                text("reclaimed"),
                payload.clone(),
            ])
            .with("run_id", run_id.clone()),
        )
        .await?;
        Ok(run_id.clone())
    })
}

/// `hermes_cli.kanban_db:_extend_live_stale_claim`
fn extend_live_stale_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        let now = locals.take("now");
        let new_expires = op(
            world,
            Op::Add,
            &now,
            &call(
                world,
                "hermes_cli.kanban_db:_resolve_claim_ttl_seconds",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET claim_expires = ? WHERE id = ? AND status = 'running'   AND claim_lock IS ?   AND claim_expires IS NOT NULL   AND claim_expires < ?"), Val::tuple([new_expires.clone(), item(world, &row, &text("id")).await?, item(world, &row, &text("claim_lock")).await?, now.clone()])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::None));
}
let run_id = call(world, "hermes_cli.kanban_db:_extend_run_claim", Args::new([conn.clone(), item(world, &row, &text("id")).await?, new_expires.clone()])).await?;
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), item(world, &row, &text("id")).await?, text("claim_extended"), { let new_3 = NewDict::default();
new_3.put(text("reason"), text("pid_alive"));
new_3.put(text("worker_pid"), call(world, "builtins:int", Args::new([item(world, &row, &text("worker_pid")).await?])).await?);
new_3.put(text("claim_lock"), item(world, &row, &text("claim_lock")).await?);
new_3.put(text("claim_expires_was"), call(world, "hermes_cli.kanban_db:_to_epoch", Args::new([item(world, &row, &text("claim_expires")).await?])).await?);
new_3.put(text("claim_expires_now"), new_expires.clone());
new_3.put(text("last_heartbeat_at"), call(world, "hermes_cli.kanban_db:_to_epoch", Args::new([item(world, &row, &text("last_heartbeat_at")).await?])).await?);
new_3.done() }]).with("run_id", run_id.clone())).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:reclaim_task`
fn reclaim_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let reason = locals.take("reason");
        let signal_fn = locals.take("signal_fn");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, claim_lock, worker_pid, worker_started_at FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if !world.is_true(&row).await? {
            return Ok(Val::Bool(false));
        }
        if (!equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("running"),
        )
        .await?)
            && (item(world, &row, &text("claim_lock")).await?.is_none())
        {
            return Ok(Val::Bool(false));
        }
        let prev_lock = item(world, &row, &text("claim_lock")).await?;
        let termination = call(
            world,
            "hermes_cli.kanban_db:_terminate_reclaimed_worker",
            Args::new([
                item(world, &row, &text("worker_pid")).await?,
                prev_lock.clone(),
            ])
            .with("signal_fn", signal_fn.clone())
            .with(
                "started_at",
                item(world, &row, &text("worker_started_at")).await?,
            ),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let retry_status = call(world, "hermes_cli.kanban_db:_retry_status_for_run", Args::new([conn.clone(), task_id.clone()])).await?;
let cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ?, claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL WHERE id = ? AND status IN ('running', 'ready', 'blocked') AND claim_lock IS ?"), Val::tuple([retry_status.clone(), task_id.clone(), prev_lock.clone()])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "hermes_cli.kanban_db:_record_reclaim", Args::new([conn.clone(), task_id.clone(), termination.clone()]).with("error", if world.is_true(&reason).await? { { let mut shown_3 = String::new();
shown_3.push_str("manual_reclaim: ");
shown_3 += &shown(world, &reason, ' ', "").await?;
Val::from(shown_3) } } else { { let mut shown_4 = String::new();
shown_4.push_str("manual_reclaim lock=");
shown_4 += &shown(world, &prev_lock, ' ', "").await?;
Val::from(shown_4) } }).with("payload", { let new_5 = NewDict::default();
new_5.put(text("manual"), Val::Bool(true));
new_5.put(text("reason"), reason.clone());
new_5.put(text("prev_lock"), prev_lock.clone());
new_5.put(text("retry_status"), retry_status.clone());
new_5.done() })).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban_db:_clear_failure_counter",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db:reassign_task`
fn reassign_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let profile = locals.take("profile");
        let reclaim_first = locals.take("reclaim_first");
        let reason = locals.take("reason");
        if world.is_true(&reclaim_first).await? {
            call(
                world,
                "hermes_cli.kanban_db:reclaim_task",
                Args::new([conn.clone(), task_id.clone()]).with("reason", {
                    let first_1 = reason.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("reassign")
                    }
                }),
            )
            .await?;
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.kanban_db:assign_task",
                    Args::new([conn.clone(), task_id.clone(), profile.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:RuntimeError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `hermes_cli.kanban_db:_verify_created_cards`
fn verify_created_cards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let completing_task_id = locals.take("completing_task_id");
        let claimed_ids = locals.take("claimed_ids");
        let ordered_ = call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &{
                            let first_4 = claimed_ids.clone();
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                list(vec![])
                            }
                        })
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let x = thing_3;
                            if !(world
                                .is_true(
                                    &world
                                        .call(
                                            &call(world, "builtins:str", Args::new([x.clone()]))
                                                .await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_1.push(
                                world
                                    .call(
                                        &call(world, "builtins:str", Args::new([x.clone()]))
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                            );
                        }
                        all_1
                    })]),
                )
                .await?]),
        )
        .await?;
        if !world.is_true(&ordered_).await? {
            return Ok(Val::tuple([list(vec![]), list(vec![])]));
        }
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT assignee FROM tasks WHERE id = ?"),
                            Val::tuple([completing_task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Ok(Val::tuple([list(vec![]), ordered_.clone()]));
        }
        let completing_assignee = item(world, &row, &text("assignee")).await?;
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([op(
                    world,
                    Op::Mul,
                    &list(vec![text("?")]),
                    &call(world, "builtins:len", Args::new([ordered_.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        let rows = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_5 = String::new();
                                shown_5.push_str("SELECT id, created_by FROM tasks WHERE id IN (");
                                shown_5 += &shown(world, &placeholders, ' ', "").await?;
                                shown_5.push_str(")");
                                Val::from(shown_5)
                            },
                            call(world, "builtins:tuple", Args::new([ordered_.clone()])).await?,
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        let found = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(world, &rows).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let r = thing_8;
                new_6.put(
                    item(world, &r, &text("id")).await?,
                    item(world, &r, &text("created_by")).await?,
                );
            }
            new_6.done()
        };
        let linked_children = call(
            world,
            "builtins:set",
            Args::new([call(
                world,
                "hermes_cli.kanban_db:child_ids",
                Args::new([conn.clone(), completing_task_id.clone()]),
            )
            .await?]),
        )
        .await?;
        let verified = list(vec![]);
        let phantom = list(vec![]);
        let mut each_9 = Each::of(world, &ordered_).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let cid = thing_10;
            let created_by = world.call(&found, "get", Args::new([cid.clone()])).await?;
            let trusted = {
                let first_14 = Val::Bool(!created_by.is_none());
                if world.is_true(&first_14).await? {
                    {
                        let first_12 = {
                            let first_13 = completing_assignee.clone();
                            if world.is_true(&first_13).await? {
                                Val::Bool(equal(world, &created_by, &completing_assignee).await?)
                            } else {
                                first_13
                            }
                        };
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            {
                                let first_11 = Val::Bool(
                                    equal(world, &created_by, &completing_task_id).await?,
                                );
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    Val::Bool(contains(world, &linked_children, &cid).await?)
                                }
                            }
                        }
                    }
                } else {
                    first_14
                }
            };
            world
                .call(
                    &if world.is_true(&trusted).await? {
                        verified.clone()
                    } else {
                        phantom.clone()
                    },
                    "append",
                    Args::new([cid.clone()]),
                )
                .await?;
        }
        Ok(Val::tuple([verified.clone(), phantom.clone()]))
    })
}

/// `hermes_cli.kanban_db:_scan_prose_for_phantom_ids`
fn scan_prose_for_phantom_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let text_ = locals.take("text");
        if !world.is_true(&text_).await? {
            return Ok(list(vec![]));
        }
        call(
            world,
            "hermes_cli.kanban_db:_missing_task_ids",
            Args::new([
                conn.clone(),
                world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([world
                            .call(
                                &world
                                    .look_up("hermes_cli.kanban_db:_TASK_ID_PROSE_RE")
                                    .await?,
                                "findall",
                                Args::new([text_.clone()]),
                            )
                            .await?]),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:HallucinatedCardsError.__init__`
fn hallucinated_cards_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let phantom = locals.take("phantom");
        let completing_task_id = locals.take("completing_task_id");
        world
            .set(
                &this,
                "phantom",
                call(world, "builtins:list", Args::new([phantom.clone()])).await?,
            )
            .await?;
        world
            .set(&this, "completing_task_id", completing_task_id.clone())
            .await?;
        world.call(&call(world, "builtins:super", Args::new([world.class_value("hermes_cli.kanban_db:HallucinatedCardsError"), this.clone()])).await?, "__init__", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("completion blocked: claimed created_cards that do not exist or were not created by this worker: ");
shown_1 += &shown(world, &world.call(&text(", "), "join", Args::new([phantom.clone()])).await?, ' ', "").await?;
Val::from(shown_1) }])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:EmptyCompletionError.__init__`
fn empty_completion_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let task_id = locals.take("task_id");
        world.set(&this, "task_id", task_id.clone()).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.kanban_db:EmptyCompletionError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("completion blocked: ");
                    shown_1 += &shown(world, &task_id, ' ', "").await?;
                    shown_1.push_str(" has no result or summary evidence");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:LiveClaimError.__init__`
fn live_claim_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let task_id = locals.take("task_id");
        world.call(&call(world, "builtins:super", Args::new([world.class_value("hermes_cli.kanban_db:LiveClaimError"), this.clone()])).await?, "__init__", Args::new([{ let mut shown_1 = String::new();
shown_1 += &shown(world, &task_id, ' ', "").await?;
shown_1.push_str(" is running under a live worker claim; pass expected_run_id (worker ownership) or force=True (explicit operator override) instead of closing the live run");
Val::from(shown_1) }])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_claim_is_live`
fn claim_is_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let trow = locals.take("trow");
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_3 = Val::Bool(
                    equal(
                        world,
                        &item(world, &trow, &text("status")).await?,
                        &text("running"),
                    )
                    .await?,
                );
                if world.is_true(&first_3).await? {
                    {
                        let first_2 =
                            Val::Bool(!item(world, &trow, &text("claim_lock")).await?.is_none());
                        if world.is_true(&first_2).await? {
                            {
                                let first_1 = item(world, &trow, &text("worker_pid")).await?;
                                if world.is_true(&first_1).await? {
                                    call(
                                        world,
                                        "hermes_cli.kanban_db:_worker_alive",
                                        Args::new([
                                            item(world, &trow, &text("worker_pid")).await?,
                                            item(world, &trow, &text("worker_started_at")).await?,
                                        ]),
                                    )
                                    .await?
                                } else {
                                    first_1
                                }
                            }
                        } else {
                            first_2
                        }
                    }
                } else {
                    first_3
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:complete_task`
fn complete_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let result = locals.take("result");
        let summary = locals.take("summary");
        let mut metadata = locals.take("metadata");
        let created_cards = locals.take("created_cards");
        let expected_run_id = locals.take("expected_run_id");
        let fire_lifecycle_hook = locals.take("fire_lifecycle_hook");
        let force = locals.take("force");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db:_parents_satisfied",
                    Args::new([conn.clone(), task_id.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let prepare_acceptance = world
            .look_up("hermes_cli.kanban_pr_acceptance_store:prepare_acceptance")
            .await?;
        let record_acceptance = world
            .look_up("hermes_cli.kanban_pr_acceptance_store:record_acceptance")
            .await?;
        let verified_cards = call(
            world,
            "hermes_cli.kanban_db:_gate_created_cards",
            Args::new([conn.clone(), task_id.clone(), created_cards.clone(), {
                let first_1 = summary.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    result.clone()
                }
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.kanban_db:_gate_empty_completion",
            Args::new([conn.clone(), task_id.clone()])
                .with("result", result.clone())
                .with("summary", summary.clone()),
        )
        .await?;
        metadata = call(
            world,
            "hermes_cli.kanban_db:_merge_completion_prose_artifacts",
            Args::new([conn.clone(), task_id.clone(), metadata.clone()])
                .with("summary", summary.clone())
                .with("result", result.clone()),
        )
        .await?;
        let handoff_summary = if !summary.is_none() {
            summary.clone()
        } else {
            result.clone()
        };
        let acceptance = world
            .call(
                &prepare_acceptance,
                "__call__",
                Args::new([
                    conn.clone(),
                    task_id.clone(),
                    expected_run_id.clone(),
                    metadata.clone(),
                ]),
            )
            .await?;
        if matches!(acceptance.clone(), Val::Bool(false)) {
            return Ok(Val::Bool(false));
        }
        let mut run_id = Val::None;
        let scope_2 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
if !(world.is_true(&call(world, "hermes_cli.kanban_db:_parents_satisfied", Args::new([conn.clone(), task_id.clone()])).await?).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
if !acceptance.is_none() && !(world.is_true(&world.call(&record_acceptance, "__call__", Args::new([conn.clone(), task_id.clone(), acceptance.clone()])).await?).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
let trow = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, claim_lock, worker_pid, worker_started_at FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
let prior_status = if world.is_true(&trow).await? { item(world, &trow, &text("status")).await? } else { Val::None };
if expected_run_id.is_none() && !world.is_true(&force).await? && world.is_true(&trow).await? && world.is_true(&call(world, "hermes_cli.kanban_db:_claim_is_live", Args::new([trow.clone()])).await?).await? {
return Err(raised(world, &call(world, "hermes_cli.kanban_db:LiveClaimError", Args::new([task_id.clone()])).await?).await);
}
let mut sql = text("\n                UPDATE tasks\n                   SET status       = 'done',\n                       result       = ?,\n                       completed_at = ?,\n                       claim_lock   = NULL,\n                       claim_expires= NULL,\n                       worker_pid   = NULL,\n                       block_kind   = NULL,\n                       block_recurrences = 0\n                 WHERE id = ?\n                   AND status IN ('running', 'ready', 'blocked', 'review')\n                ");
let mut params = Val::tuple([result.clone(), now.clone(), task_id.clone()]);
if !expected_run_id.is_none() {
sql = change(world, Op::Add, &sql, &text(" AND current_run_id = ?")).await?;
params = Val::tuple({ let mut all_4 = Vec::new();
all_4.extend(world.items(&params).await?);
all_4.push(call(world, "builtins:int", Args::new([expected_run_id.clone()])).await?);
all_4 });
}
if !equal(world, &world.get(&world.call(&conn, "execute", Args::new([sql.clone(), params.clone()])).await?, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
if world.is_instance(&metadata, &world.name("builtins:dict")?).await? {
call(world, "hermes_cli.kanban_db:_stage_completion_artifacts", Args::new([conn.clone(), task_id.clone(), metadata.clone(), now.clone()])).await?;
}
run_id = call(world, "hermes_cli.kanban_db:_end_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", text("completed")).with("status", text("done")).with("summary", handoff_summary.clone()).with("metadata", metadata.clone())).await?;
if run_id.is_none() && (world.is_true(&summary).await? || world.is_true(&metadata).await? || world.is_true(&result).await? || (equal(world, &prior_status, &text("review")).await?)) {
let [part_5, part_6] = unpack(world, &Val::tuple([handoff_summary.clone(), metadata.clone()])).await?;
let mut synth_summary = part_5;
let mut synth_metadata = part_6;
if (equal(world, &prior_status, &text("review")).await?) && !world.is_true(&synth_summary).await? && !world.is_true(&synth_metadata).await? {
synth_summary = world.look_up("hermes_cli.kanban_db:_REVIEW_APPROVED_NOTE").await?;
synth_metadata = { let new_7 = NewDict::default();
new_7.put(text("source_status"), text("review"));
new_7.put(text("approval"), text("manual"));
new_7.done() };
}
run_id = call(world, "hermes_cli.kanban_db:_synthesize_ended_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", text("completed")).with("summary", synth_summary.clone()).with("metadata", synth_metadata.clone())).await?;
}
let mut event_summary = handoff_summary.clone();
if (equal(world, &prior_status, &text("review")).await?) && !world.is_true(&event_summary).await? {
event_summary = world.look_up("hermes_cli.kanban_db:_REVIEW_APPROVED_NOTE").await?;
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("completed"), call(world, "hermes_cli.kanban_db:_completed_event_payload", Args::new([result.clone(), event_summary.clone(), verified_cards.clone(), metadata.clone()])).await?]).with("run_id", run_id.clone())).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban_db:_flag_phantom_prose_refs",
            Args::new([
                conn.clone(),
                task_id.clone(),
                run_id.clone(),
                summary.clone(),
                result.clone(),
                verified_cards.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.kanban_db:_clear_failure_counter",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.kanban_db:recompute_ready",
            Args::new([conn.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.kanban_db:_cleanup_workspace",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        let done_task = call(
            world,
            "hermes_cli.kanban_db:get_task",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if world.is_true(&fire_lifecycle_hook).await? {
            call(
                world,
                "hermes_cli.kanban_db:_fire_task_hook",
                Args::new([
                    text("kanban_task_completed"),
                    done_task.clone(),
                    task_id.clone(),
                    run_id.clone(),
                ])
                .with("summary", handoff_summary.clone()),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db:_gate_created_cards`
fn gate_created_cards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let created_cards = locals.take("created_cards");
        let preview_text = locals.take("preview_text");
        if !world.is_true(&created_cards).await? {
            return Ok(list(vec![]));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db:_verify_created_cards",
                Args::new([conn.clone(), task_id.clone(), created_cards.clone()]),
            )
            .await?,
        )
        .await?;
        let verified_cards = part_1;
        let phantom_cards = part_2;
        if world.is_true(&phantom_cards).await? {
            let scope_3 = call(
                world,
                "hermes_cli.kanban_db:write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                call(
                    world,
                    "hermes_cli.kanban_db:_append_event",
                    Args::new([
                        conn.clone(),
                        task_id.clone(),
                        text("completion_blocked_hallucination"),
                        {
                            let new_5 = NewDict::default();
                            new_5.put(text("phantom_cards"), phantom_cards.clone());
                            new_5.put(text("verified_cards"), verified_cards.clone());
                            new_5.put(text("summary_preview"), {
                                let first_6 = call(
                                    world,
                                    "hermes_cli.kanban_db:_first_line",
                                    Args::new([preview_text.clone(), Val::Int(200)]),
                                )
                                .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    Val::None
                                }
                            });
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
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db:HallucinatedCardsError",
                    Args::new([phantom_cards.clone(), task_id.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(verified_cards.clone())
    })
}

/// `hermes_cli.kanban_db:_substantive_text`
fn substantive_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = Val::Bool(!value.is_none());
                if world.is_true(&first_1).await? {
                    world
                        .call(
                            &call(world, "builtins:str", Args::new([value.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?
                } else {
                    first_1
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:_gate_empty_completion`
fn gate_empty_completion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let result = locals.take("result");
        let summary = locals.take("summary");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT status, result FROM tasks WHERE id = ?"),
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        if equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("review"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let stored = item(world, &row, &text("result")).await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db:_substantive_text",
                    Args::new([result.clone()]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db:_substantive_text",
                        Args::new([summary.clone()]),
                    )
                    .await?,
                )
                .await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db:_substantive_text",
                        Args::new([stored.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "hermes_cli.kanban_db:_append_event",
                Args::new([
                    conn.clone(),
                    task_id.clone(),
                    text("completion_blocked_empty_result"),
                    {
                        let new_3 = NewDict::default();
                        new_3.put(text("result_preview"), {
                            let first_4 = call(
                                world,
                                "hermes_cli.kanban_db:_first_line",
                                Args::new([result.clone(), Val::Int(200)]),
                            )
                            .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                Val::None
                            }
                        });
                        new_3.put(text("summary_preview"), {
                            let first_5 = call(
                                world,
                                "hermes_cli.kanban_db:_first_line",
                                Args::new([summary.clone(), Val::Int(200)]),
                            )
                            .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                Val::None
                            }
                        });
                        new_3.done()
                    },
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
        return Err(raised(
            world,
            &call(
                world,
                "hermes_cli.kanban_db:EmptyCompletionError",
                Args::new([task_id.clone()]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.kanban_db:_stage_completion_artifacts`
fn stage_completion_artifacts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let metadata = locals.take("metadata");
        let now = locals.take("now");
        let uploaded_by = locals.take("uploaded_by");
        call(
            world,
            "hermes_cli.kanban_db:_persist_scratch_completion_artifacts",
            Args::new([conn.clone(), task_id.clone(), metadata.clone()]),
        )
        .await?;
        let staged = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &metadata,
                        "pop",
                        Args::new([text("_staged_artifacts"), list(vec![])]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let stored_path = thing_3;
                all_1.push(
                    call(
                        world,
                        "hermes_cli.kanban_db:Path",
                        Args::new([stored_path.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        let mut each_4 = Each::of(world, &staged).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let path = thing_5;
            call(
                world,
                "hermes_cli.kanban_db:_insert_completion_attachment",
                Args::new([conn.clone(), task_id.clone()])
                    .with("filename", world.get(&path, "name").await?)
                    .with(
                        "stored_path",
                        call(world, "builtins:str", Args::new([path.clone()])).await?,
                    )
                    .with(
                        "size",
                        world
                            .get(
                                &world.call(&path, "stat", Args::default()).await?,
                                "st_size",
                            )
                            .await?,
                    )
                    .with("created_at", now.clone())
                    .with("uploaded_by", uploaded_by.clone()),
            )
            .await?;
        }
        Ok(staged.clone())
    })
}

/// `hermes_cli.kanban_db:_cleaned_artifact_paths`
fn cleaned_artifact_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metadata = locals.take("metadata");
        if !(world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let raw = world
            .call(&metadata, "get", Args::new([text("artifacts")]))
            .await?;
        if !(world
            .is_instance(
                &raw,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &raw).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world.is_instance(&p, &world.name("builtins:str")?).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([p.clone()])).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_1.push(
                    world
                        .call(
                            &call(world, "builtins:str", Args::new([p.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.kanban_db:_completed_event_payload`
fn completed_event_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let event_summary = locals.take("event_summary");
        let verified_cards = locals.take("verified_cards");
        let metadata = locals.take("metadata");
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(
                text("result_len"),
                if world.is_true(&result).await? {
                    call(world, "builtins:len", Args::new([result.clone()])).await?
                } else {
                    Val::Int(0)
                },
            );
            new_1.put(text("summary"), {
                let first_2 = call(
                    world,
                    "hermes_cli.kanban_db:_first_line",
                    Args::new([event_summary.clone(), Val::Int(400)]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::None
                }
            });
            new_1.done()
        };
        if world.is_true(&verified_cards).await? {
            put_item(
                world,
                &payload,
                &text("verified_cards"),
                verified_cards.clone(),
            )
            .await?;
        }
        if world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?
        {
            let cleaned = call(
                world,
                "hermes_cli.kanban_db:_cleaned_artifact_paths",
                Args::new([metadata.clone()]),
            )
            .await?;
            if world.is_true(&cleaned).await? {
                put_item(world, &payload, &text("artifacts"), cleaned.clone()).await?;
            }
        }
        Ok(payload.clone())
    })
}

/// `hermes_cli.kanban_db:_flag_phantom_prose_refs`
fn flag_phantom_prose_refs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let run_id = locals.take("run_id");
        let summary = locals.take("summary");
        let result = locals.take("result");
        let verified_cards = locals.take("verified_cards");
        let scan_text = world
            .call(
                &text(" "),
                "join",
                Args::new([call(
                    world,
                    "builtins:filter",
                    Args::new([Val::None, list(vec![summary.clone(), result.clone()])]),
                )
                .await?]),
            )
            .await?;
        if !world.is_true(&scan_text).await? {
            return Ok(Val::None);
        }
        let phantom_refs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db:_scan_prose_for_phantom_ids",
                    Args::new([conn.clone(), scan_text.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(!contains(
                    world,
                    &call(world, "builtins:set", Args::new([verified_cards.clone()])).await?,
                    &p,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        });
        if world.is_true(&phantom_refs).await? {
            let scope_4 = call(
                world,
                "hermes_cli.kanban_db:write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                call(
                    world,
                    "hermes_cli.kanban_db:_append_event",
                    Args::new([
                        conn.clone(),
                        task_id.clone(),
                        text("suspected_hallucinated_references"),
                        {
                            let new_6 = NewDict::default();
                            new_6.put(text("phantom_refs"), phantom_refs.clone());
                            new_6.put(text("source"), text("completion_summary"));
                            new_6.done()
                        },
                    ])
                    .with("run_id", run_id.clone()),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_merge_completion_prose_artifacts`
fn merge_completion_prose_artifacts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let metadata = locals.take("metadata");
        let summary = locals.take("summary");
        let result = locals.take("result");
        let workspace = call(
            world,
            "hermes_cli.kanban_db:_scratch_workspace",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if workspace.is_none() {
            return Ok(metadata.clone());
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db:_is_managed_scratch_path",
                    Args::new([workspace.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(metadata.clone());
        }
        let text_ = world
            .call(
                &text("\n"),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 =
                        Each::of(world, &Val::tuple([summary.clone(), result.clone()])).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let part = thing_3;
                        if !world.is_true(&part).await? {
                            continue;
                        }
                        all_1.push(part.clone());
                    }
                    all_1
                })]),
            )
            .await?;
        if !world.is_true(&text_).await? {
            return Ok(metadata.clone());
        }
        let prefix = call(
            world,
            "re:escape",
            Args::new([call(world, "builtins:str", Args::new([workspace.clone()])).await?]),
        )
        .await?;
        let discovered = list(vec![]);
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "re:finditer",
                Args::new([
                    op(world, Op::Add, &prefix, &text("(?:[/\\\\][^\\s`\\\"'<>]+)")).await?,
                    text_.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let match_ = thing_5;
            let raw = world
                .call(
                    &world
                        .call(&match_, "group", Args::new([Val::Int(0)]))
                        .await?,
                    "rstrip",
                    Args::new([text(".,;:!?)]}")]),
                )
                .await?;
            let candidate =
                call(world, "hermes_cli.kanban_db:Path", Args::new([raw.clone()])).await?;
            if world
                .is_true(&world.call(&candidate, "is_file", Args::default()).await?)
                .await?
            {
                world
                    .call(
                        &discovered,
                        "append",
                        Args::new([
                            call(world, "builtins:str", Args::new([candidate.clone()])).await?
                        ]),
                    )
                    .await?;
            }
        }
        if !world.is_true(&discovered).await? {
            return Ok(metadata.clone());
        }
        let updated = if world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?
        {
            call(world, "builtins:dict", Args::new([metadata.clone()])).await?
        } else {
            NewDict::default().done()
        };
        let existing = world
            .call(&updated, "get", Args::new([text("artifacts")]))
            .await?;
        let merged = if world
            .is_instance(
                &existing,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            call(world, "builtins:list", Args::new([existing.clone()])).await?
        } else {
            list(vec![])
        };
        let seen = set(world, {
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &merged).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let path_2 = thing_8;
                all_6.push(call(world, "builtins:str", Args::new([path_2.clone()])).await?);
            }
            all_6
        })
        .await?;
        let mut each_9 = Each::of(world, &discovered).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let path = thing_10;
            if !contains(world, &seen, &path).await? {
                world
                    .call(&merged, "append", Args::new([path.clone()]))
                    .await?;
                world.call(&seen, "add", Args::new([path.clone()])).await?;
            }
        }
        put_item(world, &updated, &text("artifacts"), merged.clone()).await?;
        Ok(updated.clone())
    })
}

/// `hermes_cli.kanban_db:_persist_scratch_completion_artifacts`
fn persist_scratch_completion_artifacts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let metadata = locals.take("metadata");
        let raw_artifacts = world
            .call(&metadata, "get", Args::new([text("artifacts")]))
            .await?;
        if !(world
            .is_instance(
                &raw_artifacts,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let workspace = call(
            world,
            "hermes_cli.kanban_db:_scratch_workspace",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if workspace.is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db:_managed_scratch_path_info",
                Args::new([workspace.clone()]),
            )
            .await?,
        )
        .await?;
        let is_managed = part_1;
        let board = part_2;
        if !world.is_true(&is_managed).await? {
            return Ok(Val::None);
        }
        let mut workspace_root = Val::None;
        let mut done_3 = block(async {
            workspace_root = world.call(&workspace, "resolve", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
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
        let attachment_dir = Shared::of(
            call(
                world,
                "hermes_cli.kanban_db:task_attachments_dir",
                Args::new([task_id.clone()]).with("board", board.clone()),
            )
            .await?,
        );
        let persisted = list(vec![]);
        let used_destinations = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let mut changed = Val::Bool(false);
        let discard_copies = world.closure(
            "hermes_cli.kanban_db:_persist_scratch_completion_artifacts.<locals>._discard_copies",
            &[],
            persist_scratch_completion_artifacts_discard_copies,
            vec![],
            &[
                ("attachment_dir", &attachment_dir),
                ("used_destinations", &used_destinations),
            ],
        );
        let mut resolved_src = Val::None;
        let mut exc = Val::None;
        let mut each_5 = Each::of(world, &raw_artifacts).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let item_ = thing_6;
            let artifact = if world
                .is_instance(&item_, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(
                        &call(world, "builtins:str", Args::new([item_.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            };
            if !world.is_true(&artifact).await? {
                continue;
            }
            let src = world
                .call(
                    &call(
                        world,
                        "hermes_cli.kanban_db:Path",
                        Args::new([artifact.clone()]),
                    )
                    .await?,
                    "expanduser",
                    Args::default(),
                )
                .await?;
            let mut done_7 = block(async {
                resolved_src = world.call(&src, "resolve", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                    done_7 = block(async {
                        world
                            .call(&persisted, "append", Args::new([artifact.clone()]))
                            .await?;
                        return Ok(Flow::Continue);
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
            if !(world
                .is_true(
                    &world
                        .call(
                            &resolved_src,
                            "is_relative_to",
                            Args::new([workspace_root.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(&persisted, "append", Args::new([artifact.clone()]))
                    .await?;
                continue;
            }
            let mut problem = Val::None;
            if !(world
                .is_true(&world.call(&src, "is_file", Args::default()).await?)
                .await?)
            {
                problem = {
                    let mut shown_9 = String::new();
                    shown_9.push_str(
                        "declared scratch artifact is unavailable or not a regular file: ",
                    );
                    shown_9 += &shown(world, &artifact, ' ', "").await?;
                    Val::from(shown_9)
                };
            } else if ordered(
                world,
                &world
                    .get(
                        &world.call(&resolved_src, "stat", Args::default()).await?,
                        "st_size",
                    )
                    .await?,
                &world
                    .look_up("hermes_cli.kanban_db:KANBAN_ATTACHMENT_MAX_BYTES")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                problem = {
                    let mut shown_10 = String::new();
                    shown_10.push_str("declared scratch artifact exceeds the ");
                    shown_10 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.kanban_db:KANBAN_ATTACHMENT_MAX_BYTES")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_10.push_str("-byte limit: ");
                    shown_10 += &shown(world, &artifact, ' ', "").await?;
                    Val::from(shown_10)
                };
            }
            if world.is_true(&problem).await? {
                world
                    .call(&discard_copies, "__call__", Args::default())
                    .await?;
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_db:ArtifactPreservationError",
                        Args::new([problem.clone()]),
                    )
                    .await?,
                )
                .await);
            }
            let mut dest = Val::None;
            let mut done_11 = block(async {
                world
                    .call(
                        &attachment_dir.get(),
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
                dest = call(
                    world,
                    "hermes_cli.kanban_db:_unique_attachment_path",
                    Args::new([
                        attachment_dir.get(),
                        world.get(&resolved_src, "name").await?,
                        used_destinations.get(),
                    ]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.kanban_db:_copy_capped",
                    Args::new([resolved_src.clone(), dest.clone(), artifact.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_11 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_12.clone());
                    done_11 = block(async {
                        if !dest.is_none() {
                            let scope_13 = call(
                                world,
                                "contextlib:suppress",
                                Args::new([world.name("builtins:OSError")?]),
                            )
                            .await?;
                            enter(world, &scope_13).await?;
                            let done_14 = block(async {
                                world
                                    .call(
                                        &dest,
                                        "unlink",
                                        Args::default().with("missing_ok", Val::Bool(true)),
                                    )
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                            match leave(world, &scope_13, done_14).await? {
                                Flow::Next => {}
                                flow @ Flow::Return(_) => return Ok(flow),
                                flow => return Ok(flow),
                            }
                        }
                        world
                            .call(&discard_copies, "__call__", Args::default())
                            .await?;
                        if world
                            .is_instance(
                                &exc,
                                &world
                                    .look_up("hermes_cli.kanban_db:ArtifactPreservationError")
                                    .await?,
                            )
                            .await?
                        {
                            return Err(error_12.clone());
                        }
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_db:ArtifactPreservationError",
                                Args::new([{
                                    let mut shown_15 = String::new();
                                    shown_15
                                        .push_str("could not preserve declared scratch artifact ");
                                    shown_15 += &shown(world, &artifact, ' ', "").await?;
                                    shown_15.push_str(": ");
                                    shown_15 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_15)
                                }]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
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
            world
                .call(&used_destinations.get(), "add", Args::new([dest.clone()]))
                .await?;
            world
                .call(
                    &persisted,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.call(&dest, "resolve", Args::default()).await?]),
                    )
                    .await?]),
                )
                .await?;
            changed = Val::Bool(true);
        }
        if world.is_true(&changed).await? {
            put_item(world, &metadata, &text("artifacts"), persisted.clone()).await?;
            put_item(
                world,
                &metadata,
                &text("_staged_artifacts"),
                list({
                    let mut all_16 = Vec::new();
                    let mut each_17 = Each::of(world, &persisted).await?;
                    while let Some(thing_18) = each_17.next(world).await? {
                        let path = thing_18;
                        if !(world
                            .is_true(
                                &world
                                    .call(
                                        &path,
                                        "startswith",
                                        Args::new([call(
                                            world,
                                            "builtins:str",
                                            Args::new([world
                                                .call(
                                                    &attachment_dir.get(),
                                                    "resolve",
                                                    Args::default(),
                                                )
                                                .await?]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_16.push(path.clone());
                    }
                    all_16
                }),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_persist_scratch_completion_artifacts.<locals>._discard_copies`
fn persist_scratch_completion_artifacts_discard_copies(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attachment_dir = locals.shared("attachment_dir");
        let used_destinations = locals.shared("used_destinations");
        call(
            world,
            "hermes_cli.kanban_db:_discard_staged_copies",
            Args::new([used_destinations.get(), attachment_dir.get()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_discard_staged_copies`
fn discard_staged_copies(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let copies = locals.take("copies");
        let attachment_dir = locals.take("attachment_dir");
        let mut each_1 = Each::of(world, &copies).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let copied = thing_2;
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.kanban_db:Path",
                            Args::new([copied.clone()]),
                        )
                        .await?,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let scope_5 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            world
                .call(&attachment_dir, "rmdir", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_copy_capped`
fn copy_capped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let src = locals.take("src");
        let dest = locals.take("dest");
        let artifact = locals.take("artifact");
        let scope_1 = world.call(&src, "open", Args::new([text("rb")])).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let source_file = entered_3;
            let scope_4 = world.call(&dest, "open", Args::new([text("xb")])).await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let destination_file = entered_6;
                let mut copied = Val::Int(0);
                let mut chunk = Val::None;
                while world
                    .is_true(&{
                        chunk = world
                            .call(
                                &source_file,
                                "read",
                                Args::new([
                                    op(world, Op::Mul, &Val::Int(1024), &Val::Int(1024)).await?
                                ]),
                            )
                            .await?;
                        chunk.clone()
                    })
                    .await?
                {
                    copied = change(
                        world,
                        Op::Add,
                        &copied,
                        &call(world, "builtins:len", Args::new([chunk.clone()])).await?,
                    )
                    .await?;
                    if ordered(
                        world,
                        &copied,
                        &world
                            .look_up("hermes_cli.kanban_db:KANBAN_ATTACHMENT_MAX_BYTES")
                            .await?,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_db:ArtifactPreservationError",
                                Args::new([{
                                    let mut shown_7 = String::new();
                                    shown_7.push_str(
                                        "declared scratch artifact grew beyond the size limit: ",
                                    );
                                    shown_7 += &shown(world, &artifact, ' ', "").await?;
                                    Val::from(shown_7)
                                }]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    world
                        .call(&destination_file, "write", Args::new([chunk.clone()]))
                        .await?;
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
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_insert_completion_attachment`
fn insert_completion_attachment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let filename = locals.take("filename");
        let stored_path = locals.take("stored_path");
        let size = locals.take("size");
        let created_at = locals.take("created_at");
        let uploaded_by = locals.take("uploaded_by");
        world.call(&conn, "execute", Args::new([text("INSERT INTO task_attachments (task_id, filename, stored_path, content_type, size, uploaded_by, created_at) VALUES (?, ?, ?, NULL, ?, ?, ?)"), Val::tuple([task_id.clone(), filename.clone(), stored_path.clone(), size.clone(), uploaded_by.clone(), created_at.clone()])])).await?;
        call(
            world,
            "hermes_cli.kanban_db:_append_event",
            Args::new([conn.clone(), task_id.clone(), text("attached"), {
                let new_1 = NewDict::default();
                new_1.put(text("filename"), filename.clone());
                new_1.put(text("size"), size.clone());
                new_1.put(text("by"), uploaded_by.clone());
                new_1.done()
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_unique_attachment_path`
fn unique_attachment_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let filename = locals.take("filename");
        let used = locals.take("used");
        let safe_name = {
            let first_1 = world
                .get(
                    &call(
                        world,
                        "hermes_cli.kanban_db:Path",
                        Args::new([filename.clone()]),
                    )
                    .await?,
                    "name",
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("artifact")
            }
        };
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                {
                    let first_2 = world
                        .get(
                            &call(
                                world,
                                "hermes_cli.kanban_db:Path",
                                Args::new([safe_name.clone()]),
                            )
                            .await?,
                            "stem",
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("artifact")
                    }
                },
                world
                    .get(
                        &call(
                            world,
                            "hermes_cli.kanban_db:Path",
                            Args::new([safe_name.clone()]),
                        )
                        .await?,
                        "suffix",
                    )
                    .await?,
            ]),
        )
        .await?;
        let stem = part_3;
        let suffix = part_4;
        let mut candidate = op(world, Op::Div, &directory, &safe_name).await?;
        let mut idx = Val::Int(1);
        while (contains(world, &used, &candidate).await?)
            || world
                .is_true(&world.call(&candidate, "exists", Args::default()).await?)
                .await?
        {
            candidate = op(world, Op::Div, &directory, &{
                let mut shown_5 = String::new();
                shown_5 += &shown(world, &stem, ' ', "").await?;
                shown_5.push_str("_");
                shown_5 += &shown(world, &idx, ' ', "").await?;
                shown_5 += &shown(world, &suffix, ' ', "").await?;
                Val::from(shown_5)
            })
            .await?;
            idx = change(world, Op::Add, &idx, &Val::Int(1)).await?;
        }
        Ok(candidate.clone())
    })
}

/// `hermes_cli.kanban_db:edit_task`
fn edit_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let title = locals.take("title");
        let body = locals.take("body");
        let priority = locals.take("priority");
        let result = locals.take("result");
        let summary = locals.take("summary");
        let metadata = locals.take("metadata");
        let board = locals.take("board");
        let changed_fields = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("title"), title.clone()]),
                    Val::tuple([text("body"), body.clone()]),
                    Val::tuple([text("priority"), priority.clone()]),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let field_2 = part_4;
                let value_2 = part_5;
                if !!value_2.is_none() {
                    continue;
                }
                all_1.push(field_2.clone());
            }
            all_1
        });
        let scope_6 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
let status = call(world, "hermes_cli.kanban_db:_task_status", Args::new([conn.clone(), task_id.clone()])).await?;
if status.is_none() || (!result.is_none() && (!equal(world, &status, &text("done")).await?)) {
return Ok(Flow::Return(Val::Bool(false)));
}
let assignments = list(vec![]);
let params = list(vec![]);
let mut each_8 = Each::of(world, &Val::tuple([Val::tuple([text("title"), title.clone()]), Val::tuple([text("body"), body.clone()]), Val::tuple([text("priority"), priority.clone()])])).await?;
while let Some(thing_9) = each_8.next(world).await? {
let [part_10, part_11] = unpack(world, &thing_9).await?;
let field = part_10;
let value = part_11;
if !value.is_none() {
world.call(&assignments, "append", Args::new([{ let mut shown_12 = String::new();
shown_12 += &shown(world, &field, ' ', "").await?;
shown_12.push_str(" = ?");
Val::from(shown_12) }])).await?;
world.call(&params, "append", Args::new([value.clone()])).await?;
}
}
if !result.is_none() {
world.call(&assignments, "append", Args::new([text("result = ?")])).await?;
world.call(&params, "append", Args::new([result.clone()])).await?;
world.call(&changed_fields, "append", Args::new([text("result")])).await?;
}
if !world.is_true(&assignments).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
world.call(&conn, "execute", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("UPDATE tasks SET ");
shown_13 += &shown(world, &world.call(&text(", "), "join", Args::new([assignments.clone()])).await?, ' ', "").await?;
shown_13.push_str(" WHERE id = ?");
Val::from(shown_13) }, Val::tuple({ let mut all_14 = Vec::new();
all_14.extend(world.items(&params).await?);
all_14.push(task_id.clone());
all_14 })])).await?;
if !priority.is_none() {
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("reprioritized"), { let new_15 = NewDict::default();
new_15.put(text("priority"), priority.clone());
new_15.done() }])).await?;
}
if result.is_none() {
let non_priority_fields = list({ let mut all_16 = Vec::new();
let mut each_17 = Each::of(world, &changed_fields).await?;
while let Some(thing_18) = each_17.next(world).await? {
let field_2 = thing_18;
if !(!equal(world, &field_2, &text("priority")).await?) { continue; }
all_16.push(field_2.clone());
}
all_16 });
if world.is_true(&non_priority_fields).await? {
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("edited"), { let new_19 = NewDict::default();
new_19.put(text("fields"), non_priority_fields.clone());
new_19.done() }])).await?;
}
}
else {
let handoff_summary = if !summary.is_none() { summary.clone() } else { result.clone() };
world.call(&changed_fields, "append", Args::new([text("summary")])).await?;
if !metadata.is_none() {
world.call(&changed_fields, "append", Args::new([text("metadata")])).await?;
}
let run = world.call(&world.call(&conn, "execute", Args::new([text("\n            SELECT id FROM task_runs\n             WHERE task_id = ?\n               AND outcome = 'completed'\n             ORDER BY COALESCE(ended_at, started_at, 0) DESC, id DESC\n             LIMIT 1\n            "), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
let mut run_id = Val::None;
if run.is_none() {
run_id = call(world, "hermes_cli.kanban_db:_synthesize_ended_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", text("completed")).with("summary", handoff_summary.clone()).with("metadata", metadata.clone())).await?;
}
else {
run_id = call(world, "builtins:int", Args::new([item(world, &run, &text("id")).await?])).await?;
world.call(&conn, "execute", Args::new([text("UPDATE task_runs SET summary = ? WHERE id = ?"), Val::tuple([handoff_summary.clone(), run_id.clone()])])).await?;
if !metadata.is_none() {
world.call(&conn, "execute", Args::new([text("UPDATE task_runs SET metadata = ? WHERE id = ?"), Val::tuple([call(world, "json:dumps", Args::new([metadata.clone()]).with("ensure_ascii", Val::Bool(false))).await?, run_id.clone()])])).await?;
}
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("edited"), { let new_20 = NewDict::default();
new_20.put(text("fields"), op(world, Op::Add, &list(vec![text("result"), text("summary")]), &if !metadata.is_none() { list(vec![text("metadata")]) } else { list(vec![]) }).await?);
new_20.put(text("result_len"), if world.is_true(&result).await? { call(world, "builtins:len", Args::new([result.clone()])).await? } else { Val::Int(0) });
new_20.put(text("summary"), { let first_21 = call(world, "hermes_cli.kanban_db:_first_line", Args::new([handoff_summary.clone(), Val::Int(400)])).await?;
if world.is_true(&first_21).await? { first_21 } else { Val::None } });
new_20.done() }]).with("run_id", run_id.clone())).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban_db:notify_task_updated",
            Args::new([conn.clone(), task_id.clone(), changed_fields.clone()])
                .with("board", board.clone()),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db:block_task`
fn block_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let reason = locals.take("reason");
        let mut kind = locals.take("kind");
        let expected_run_id = locals.take("expected_run_id");
        if !kind.is_none()
            && (!contains(
                world,
                &world
                    .look_up("hermes_cli.kanban_db:VALID_BLOCK_KINDS")
                    .await?,
                &kind,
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
                        shown_1.push_str("block kind must be one of ");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world
                                    .look_up("hermes_cli.kanban_db:VALID_BLOCK_KINDS")
                                    .await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" or None");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut run_id = Val::None;
        let mut blocked_task = Val::None;
        let scope_2 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
let cur_row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, block_kind, block_recurrences FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if cur_row.is_none() {
return Ok(Flow::Return(Val::Bool(false)));
}
if equal(world, &item(world, &cur_row, &text("status")).await?, &text("blocked")).await? {
if kind.is_none() || !expected_run_id.is_none() || (!call(world, "hermes_cli.kanban_db:_row_get", Args::new([cur_row.clone(), text("block_kind")])).await?.is_none()) {
return Ok(Flow::Return(Val::Bool(false)));
}
let classified = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE tasks SET block_kind = ?, block_recurrences = 1 WHERE id = ? AND status = 'blocked' AND block_kind IS NULL AND current_run_id IS NULL"), Val::tuple([kind.clone(), task_id.clone()])])).await?, "rowcount").await?;
if !equal(world, &classified, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("blocked"), { let new_4 = NewDict::default();
new_4.put(text("kind"), kind.clone());
new_4.put(text("reason"), reason.clone());
new_4.put(text("classified_in_place"), Val::Bool(true));
new_4.done() }])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
let source_status = if equal(world, &item(world, &cur_row, &text("status")).await?, &text("running")).await? { call(world, "hermes_cli.kanban_db:_retry_status_for_run", Args::new([conn.clone(), task_id.clone()])).await? } else { text("ready") };
let requested_kind = kind.clone();
let mut rekind_reason = Val::None;
if (equal(world, &kind, &text("dependency")).await?) && world.is_true(&call(world, "hermes_cli.kanban_db:_parents_satisfied", Args::new([conn.clone(), task_id.clone()])).await?).await? {
kind = text("needs_input");
rekind_reason = text("no_open_parent");
}
let [part_6, part_7, part_8, part_9, part_10] = unpack(world, &call(world, "hermes_cli.kanban_db:_route_block", Args::new([kind.clone(), reason.clone(), source_status.clone()]).with("prev_kind", call(world, "hermes_cli.kanban_db:_row_get", Args::new([cur_row.clone(), text("block_kind")])).await?).with("prev_recurrences", call(world, "builtins:int", Args::new([{ let first_5 = call(world, "hermes_cli.kanban_db:_row_get", Args::new([cur_row.clone(), text("block_recurrences")])).await?;
if world.is_true(&first_5).await? { first_5 } else { Val::Int(0) } }])).await?)).await?).await?;
let new_status = part_6;
let event_kind = part_7;
let set_sql = part_8;
let mut params = part_9;
let payload = part_10;
if world.is_true(&rekind_reason).await? {
put_item(world, &payload, &text("requested_kind"), requested_kind.clone()).await?;
put_item(world, &payload, &text("rekind_reason"), rekind_reason.clone()).await?;
}
let mut sql = { let mut shown_11 = String::new();
shown_11.push_str("\n                UPDATE tasks\n                   SET status        = '");
shown_11 += &shown(world, &new_status, ' ', "").await?;
shown_11.push_str("',\n                       claim_lock    = NULL,\n                       claim_expires = NULL,\n                       worker_pid    = NULL,\n                       ");
shown_11 += &shown(world, &set_sql, ' ', "").await?;
shown_11.push_str("\n                 WHERE id = ?\n                   AND status IN ('running', 'ready')\n                ");
Val::from(shown_11) };
params = Val::tuple({ let mut all_12 = Vec::new();
all_12.extend(world.items(&params).await?);
all_12.push(task_id.clone());
all_12 });
if !expected_run_id.is_none() {
sql = change(world, Op::Add, &sql, &text(" AND current_run_id = ?")).await?;
params = Val::tuple({ let mut all_13 = Vec::new();
all_13.extend(world.items(&params).await?);
all_13.push(call(world, "builtins:int", Args::new([expected_run_id.clone()])).await?);
all_13 });
}
if !equal(world, &world.get(&world.call(&conn, "execute", Args::new([sql.clone(), params.clone()])).await?, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
run_id = call(world, "hermes_cli.kanban_db:_end_or_synthesize_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", text("blocked")).with("status", text("blocked")).with("summary", reason.clone()).with("synthesize", call(world, "builtins:bool", Args::new([reason.clone()])).await?)).await?;
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), event_kind.clone(), payload.clone()]).with("run_id", run_id.clone())).await?;
blocked_task = call(world, "hermes_cli.kanban_db:get_task", Args::new([conn.clone(), task_id.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban_db:_fire_task_hook",
            Args::new([
                text("kanban_task_blocked"),
                blocked_task.clone(),
                task_id.clone(),
                run_id.clone(),
            ])
            .with("reason", reason.clone()),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db:_route_block`
fn route_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let reason = locals.take("reason");
        let source_status = locals.take("source_status");
        let prev_kind = locals.take("prev_kind");
        let prev_recurrences = locals.take("prev_recurrences");
        let mut payload = {
            let new_1 = NewDict::default();
            new_1.put(text("reason"), reason.clone());
            new_1.put(text("kind"), kind.clone());
            new_1.put(text("source_status"), source_status.clone());
            new_1.done()
        };
        if equal(world, &kind, &text("dependency")).await? {
            return Ok(Val::tuple([
                text("todo"),
                text("dependency_wait"),
                text("block_kind    = ?"),
                Val::tuple([kind.clone()]),
                payload.clone(),
            ]));
        }
        let recurrences = if equal(world, &prev_kind, &kind).await? {
            op(world, Op::Add, &prev_recurrences, &Val::Int(1)).await?
        } else {
            Val::Int(1)
        };
        let set_sql = text("block_kind    = ?,\n                       block_recurrences = ?");
        payload = {
            let new_2 = NewDict::default();
            new_2.put(text("reason"), reason.clone());
            new_2.put(text("kind"), kind.clone());
            new_2.put(text("recurrences"), recurrences.clone());
            new_2.put(text("source_status"), source_status.clone());
            new_2.done()
        };
        if ordered(
            world,
            &recurrences,
            &world
                .look_up("hermes_cli.kanban_db:BLOCK_RECURRENCE_LIMIT")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            put_item(
                world,
                &payload,
                &text("limit"),
                world
                    .look_up("hermes_cli.kanban_db:BLOCK_RECURRENCE_LIMIT")
                    .await?,
            )
            .await?;
            return Ok(Val::tuple([
                text("triage"),
                text("block_loop_detected"),
                set_sql.clone(),
                Val::tuple([kind.clone(), recurrences.clone()]),
                payload.clone(),
            ]));
        }
        Ok(Val::tuple([
            text("blocked"),
            text("blocked"),
            set_sql.clone(),
            Val::tuple([kind.clone(), recurrences.clone()]),
            payload.clone(),
        ]))
    })
}

/// `hermes_cli.kanban_db:redact_review_value`
fn redact_review_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            let redact_sensitive_text = world.look_up("agent.redact:redact_sensitive_text").await?;
            return world
                .call(
                    &redact_sensitive_text,
                    "__call__",
                    Args::new([value.clone()]).with("force", Val::Bool(true)),
                )
                .await;
        }
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                let mut each_2 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let key = part_4;
                    let item_ = part_5;
                    new_1.put(
                        key.clone(),
                        call(
                            world,
                            "hermes_cli.kanban_db:redact_review_value",
                            Args::new([item_.clone()]),
                        )
                        .await?,
                    );
                }
                new_1.done()
            });
        }
        if world
            .is_instance(&value, &world.name("builtins:list")?)
            .await?
        {
            return Ok(list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &value).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let item_ = thing_8;
                    all_6.push(
                        call(
                            world,
                            "hermes_cli.kanban_db:redact_review_value",
                            Args::new([item_.clone()]),
                        )
                        .await?,
                    );
                }
                all_6
            }));
        }
        if world
            .is_instance(&value, &world.name("builtins:tuple")?)
            .await?
        {
            return call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &value).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let item_ = thing_11;
                        all_9.push(
                            call(
                                world,
                                "hermes_cli.kanban_db:redact_review_value",
                                Args::new([item_.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_9
                })]),
            )
            .await;
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.kanban_db:request_review`
fn request_review(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut summary = locals.take("summary");
        let mut metadata = locals.take("metadata");
        let mut reviewer = locals.take("reviewer");
        let expected_run_id = locals.take("expected_run_id");
        let force = locals.take("force");
        let with_reason = locals.shared("with_reason");
        let ret = world.closure(
            "hermes_cli.kanban_db:request_review.<locals>._ret",
            &[],
            request_review_ret,
            vec![
                Param {
                    name: "ok",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "reason",
                    kind: "",
                    default: Some(Val::None),
                },
            ],
            &[("with_reason", &with_reason)],
        );
        summary = call(
            world,
            "hermes_cli.kanban_db:redact_review_value",
            Args::new([summary.clone()]),
        )
        .await?;
        metadata = call(
            world,
            "hermes_cli.kanban_db:redact_review_value",
            Args::new([metadata.clone()]),
        )
        .await?;
        metadata = call(
            world,
            "hermes_cli.kanban_db:_merge_completion_prose_artifacts",
            Args::new([conn.clone(), task_id.clone(), metadata.clone()])
                .with("summary", summary.clone())
                .with("result", Val::None),
        )
        .await?;
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let mut staged_copies = list(vec![]);
        let mut done_1 = block(async {
let scope_2 = call(world, "hermes_cli.kanban_db:write_txn", Args::new([conn.clone()])).await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
if !(world.is_true(&call(world, "hermes_cli.kanban_db:_parents_satisfied", Args::new([conn.clone(), task_id.clone()])).await?).await?) {
return Ok(Flow::Return(world.call(&ret, "__call__", Args::new([Val::Bool(false), text("parent dependencies are not satisfied")])).await?));
}
let trow = world.call(&world.call(&conn, "execute", Args::new([text("SELECT assignee, status, claim_lock, current_run_id, worker_pid, worker_started_at FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if trow.is_none() {
return Ok(Flow::Return(world.call(&ret, "__call__", Args::new([Val::Bool(false), text("task not found")])).await?));
}
if expected_run_id.is_none() && !world.is_true(&force).await? && world.is_true(&call(world, "hermes_cli.kanban_db:_claim_is_live", Args::new([trow.clone()])).await?).await? {
return Ok(Flow::Return(world.call(&ret, "__call__", Args::new([Val::Bool(false), text("task is running under a live claim; pass expected_run_id (worker ownership) or force=True (explicit operator override) instead of clearing the live run's claim")])).await?));
}
if reviewer.is_none() {
reviewer = call(world, "hermes_cli.kanban_db:_prior_reviewer", Args::new([conn.clone(), task_id.clone()])).await?;
if matches!(reviewer.clone(), Val::Bool(false)) {
return Ok(Flow::Return(world.call(&ret, "__call__", Args::new([Val::Bool(false), text("re-review has no durable reviewer provenance (the latest changes_requested event is missing or malformed); pass reviewer= explicitly")])).await?));
}
}
reviewer = call(world, "hermes_cli.kanban_db:_canonical_assignee", Args::new([reviewer.clone()])).await?;
let mut implementer = Val::None;
if !item(world, &trow, &text("current_run_id")).await?.is_none() {
let arow = world.call(&world.call(&conn, "execute", Args::new([text("SELECT profile FROM task_runs WHERE id = ?"), Val::tuple([item(world, &trow, &text("current_run_id")).await?])])).await?, "fetchone", Args::default()).await?;
implementer = if world.is_true(&arow).await? { item(world, &arow, &text("profile")).await? } else { Val::None };
}
if implementer.is_none() && (!equal(world, &item(world, &trow, &text("assignee")).await?, &reviewer).await?) {
implementer = item(world, &trow, &text("assignee")).await?;
}
let assignee_sql = if !reviewer.is_none() { text(", assignee = ?") } else { text("") };
let run_guard = if expected_run_id.is_none() { text("") } else { text(" AND current_run_id = ?") };
let params = Val::tuple({ let mut all_4 = Vec::new();
all_4.extend(world.items(&if reviewer.is_none() { Val::tuple([]) } else { Val::tuple([reviewer.clone()]) }).await?);
all_4.push(task_id.clone());
all_4.extend(world.items(&if expected_run_id.is_none() { Val::tuple([]) } else { Val::tuple([call(world, "builtins:int", Args::new([expected_run_id.clone()])).await?]) }).await?);
all_4 });
let cur = world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &text("\n                UPDATE tasks\n                   SET status        = 'review',\n                       claim_lock    = NULL,\n                       claim_expires = NULL,\n                       worker_pid    = NULL\n                "), &assignee_sql).await?, &text("\n                 WHERE id = ?\n                   AND status IN ('running', 'ready')\n                ")).await?, &run_guard).await?, params.clone()])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(world.call(&ret, "__call__", Args::new([Val::Bool(false), text("task is not in running/ready (or expected_run_id did not match the current run)")])).await?));
}
if world.is_instance(&metadata, &world.name("builtins:dict")?).await? {
staged_copies = call(world, "hermes_cli.kanban_db:_stage_completion_artifacts", Args::new([conn.clone(), task_id.clone(), metadata.clone(), now.clone()]).with("uploaded_by", text("kanban_request_review"))).await?;
}
let run_id = call(world, "hermes_cli.kanban_db:_end_or_synthesize_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", text("review_requested")).with("status", text("review")).with("summary", summary.clone()).with("metadata", metadata.clone()).with("synthesize", call(world, "builtins:bool", Args::new([{ let first_5 = summary.clone();
if world.is_true(&first_5).await? { first_5 } else { metadata.clone() } }])).await?).with("profile", implementer.clone())).await?;
let payload = { let new_6 = NewDict::default();
new_6.put(text("summary"), { let first_7 = call(world, "hermes_cli.kanban_db:_first_line", Args::new([summary.clone(), Val::Int(400)])).await?;
if world.is_true(&first_7).await? { first_7 } else { Val::None } });
new_6.put(text("implementer"), implementer.clone());
new_6.put(text("reviewer"), reviewer.clone());
new_6.done() };
let staged = call(world, "hermes_cli.kanban_db:_cleaned_artifact_paths", Args::new([metadata.clone()])).await?;
if world.is_true(&staged).await? {
put_item(world, &payload, &text("artifacts"), staged.clone()).await?;
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("review_requested"), payload.clone()]).with("run_id", run_id.clone())).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    if world.is_true(&staged_copies).await? {
                        call(
                            world,
                            "hermes_cli.kanban_db:_discard_staged_copies",
                            Args::new([
                                staged_copies.clone(),
                                world
                                    .get(
                                        &item(world, &staged_copies, &Val::Int(0)).await?,
                                        "parent",
                                    )
                                    .await?,
                            ]),
                        )
                        .await?;
                    }
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(&ret, "__call__", Args::new([Val::Bool(true)]))
            .await
    })
}

/// `hermes_cli.kanban_db:request_review.<locals>._ret`
fn request_review_ret(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ok_ = locals.take("ok");
        let reason = locals.take("reason");
        let with_reason = locals.shared("with_reason");
        Ok(if world.is_true(&with_reason.get()).await? {
            Val::tuple([ok_.clone(), reason.clone()])
        } else {
            ok_.clone()
        })
    })
}

/// `hermes_cli.kanban_db:_prior_reviewer`
fn prior_reviewer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let changes_run = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM task_runs WHERE task_id = ? AND outcome = 'changes_requested' ORDER BY id DESC LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if changes_run.is_none() {
            return Ok(Val::None);
        }
        let changes_event = call(
            world,
            "hermes_cli.kanban_db:_latest_event",
            Args::new([
                conn.clone(),
                task_id.clone(),
                text("changes_requested"),
                item(world, &changes_run, &text("id")).await?,
            ]),
        )
        .await?;
        let reviewer = world
            .call(
                &call(
                    world,
                    "hermes_cli.kanban_db:_json_dict",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_db:_row_get",
                        Args::new([changes_event.clone(), text("payload")]),
                    )
                    .await?]),
                )
                .await?,
                "get",
                Args::new([text("reviewer")]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&reviewer, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&reviewer, "strip", Args::default()).await?)
                    .await?
            {
                reviewer.clone()
            } else {
                Val::Bool(false)
            },
        )
    })
}

/// `hermes_cli.kanban_db:_nonblank_str`
fn nonblank_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&value, "strip", Args::default()).await?)
                    .await?
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.kanban_db:request_changes`
fn request_changes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut reason = locals.take("reason");
        let expected_run_id = locals.take("expected_run_id");
        reason = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_db:redact_review_value",
                        Args::new([{
                            let first_1 = reason.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&reason).await? {
            return Ok(Val::tuple([Val::Bool(false), text("reason is required")]));
        }
        let mut implementer = Val::None;
        let scope_2 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
let task_row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, assignee, current_run_id FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if task_row.is_none() {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), text("task not found")])));
}
let current_run_id = item(world, &task_row, &text("current_run_id")).await?;
if (!equal(world, &item(world, &task_row, &text("status")).await?, &text("running")).await?) || current_run_id.is_none() {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), text("task is not in an active review run")])));
}
if !expected_run_id.is_none() && (!equal(world, &call(world, "builtins:int", Args::new([current_run_id.clone()])).await?, &call(world, "builtins:int", Args::new([expected_run_id.clone()])).await?).await?) {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), text("run_id mismatch")])));
}
let claimed_event = call(world, "hermes_cli.kanban_db:_latest_event", Args::new([conn.clone(), task_id.clone(), text("claimed"), current_run_id.clone()])).await?;
let claimed_payload = call(world, "hermes_cli.kanban_db:_json_dict", Args::new([call(world, "hermes_cli.kanban_db:_row_get", Args::new([claimed_event.clone(), text("payload")])).await?])).await?;
if !equal(world, &world.call(&claimed_payload, "get", Args::new([text("source_status")])).await?, &text("review")).await? {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), text("active run was not claimed from review")])));
}
let requested_event = call(world, "hermes_cli.kanban_db:_latest_event", Args::new([conn.clone(), task_id.clone(), text("review_requested")])).await?;
if requested_event.is_none() {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), text("no prior review_requested event")])));
}
implementer = call(world, "hermes_cli.kanban_db:_nonblank_str", Args::new([world.call(&call(world, "hermes_cli.kanban_db:_json_dict", Args::new([item(world, &requested_event, &text("payload")).await?])).await?, "get", Args::new([text("implementer")])).await?])).await?;
if implementer.is_none() {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), text("review handoff has no valid implementer provenance")])));
}
let reviewer = call(world, "hermes_cli.kanban_db:_canonical_assignee", Args::new([call(world, "hermes_cli.kanban_db:_nonblank_str", Args::new([item(world, &task_row, &text("assignee")).await?])).await?])).await?;
let new_status = call(world, "hermes_cli.kanban_db:_landing_status_after_parents", Args::new([conn.clone(), task_id.clone()])).await?;
let cur = world.call(&conn, "execute", Args::new([text("\n            UPDATE tasks\n               SET status = ?,\n                   assignee = COALESCE(?, assignee),\n                   claim_lock = NULL,\n                   claim_expires = NULL,\n                   worker_pid = NULL, worker_started_at = NULL\n             WHERE id = ? AND status = 'running' AND current_run_id = ?\n            "), Val::tuple([new_status.clone(), implementer.clone(), task_id.clone(), call(world, "builtins:int", Args::new([current_run_id.clone()])).await?])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), text("task changed during review handoff")])));
}
let run_id = call(world, "hermes_cli.kanban_db:_end_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", text("changes_requested")).with("status", new_status.clone()).with("summary", reason.clone())).await?;
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("changes_requested"), { let new_4 = NewDict::default();
new_4.put(text("reason"), reason.clone());
new_4.put(text("implementer"), implementer.clone());
new_4.put(text("reviewer"), reviewer.clone());
new_4.put(text("status"), new_status.clone());
new_4.done() }]).with("run_id", run_id.clone())).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([Val::Bool(true), implementer.clone()]))
    })
}

/// `hermes_cli.kanban_db:promote_task`
fn promote_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let actor = locals.take("actor");
        let reason = locals.take("reason");
        let dry_run = locals.take("dry_run");
        let cur_status = call(
            world,
            "hermes_cli.kanban_db:_task_status",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if cur_status.is_none() {
            return Ok(Val::tuple([Val::Bool(false), {
                let mut shown_1 = String::new();
                shown_1.push_str("task ");
                shown_1 += &shown(world, &task_id, ' ', "").await?;
                shown_1.push_str(" not found");
                Val::from(shown_1)
            }]));
        }
        if !contains(
            world,
            &Val::tuple([text("todo"), text("blocked")]),
            &cur_status,
        )
        .await?
        {
            return Ok(Val::tuple([Val::Bool(false), {
                let mut shown_2 = String::new();
                shown_2.push_str("task ");
                shown_2 += &shown(world, &task_id, ' ', "").await?;
                shown_2.push_str(" is ");
                shown_2 += &shown(world, &cur_status, 'r', "").await?;
                shown_2.push_str("; promote only applies to 'todo' or 'blocked'");
                Val::from(shown_2)
            }]));
        }
        let parents = world.call(&world.call(&conn, "execute", Args::new([text("SELECT t.id, t.status FROM tasks t JOIN task_links l ON l.parent_id = t.id WHERE l.child_id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchall", Args::default()).await?;
        let unsatisfied = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &parents).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let p = thing_5;
                if !(!contains(
                    world,
                    &Val::tuple([text("done"), text("archived")]),
                    &item(world, &p, &text("status")).await?,
                )
                .await?)
                {
                    continue;
                }
                all_3.push(item(world, &p, &text("id")).await?);
            }
            all_3
        });
        if world.is_true(&unsatisfied).await? {
            return Ok(Val::tuple([Val::Bool(false), {
                let mut shown_6 = String::new();
                shown_6.push_str("unsatisfied parent dependencies: ");
                shown_6 += &shown(
                    world,
                    &world
                        .call(&text(", "), "join", Args::new([unsatisfied.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(" (the ready -> running claim re-checks parents, so promotion cannot bypass them; complete the parents or drop the link with `hermes kanban unlink <parent_id> ");
                shown_6 += &shown(world, &task_id, ' ', "").await?;
                shown_6.push_str("`)");
                Val::from(shown_6)
            }]));
        }
        if world.is_true(&dry_run).await? {
            return Ok(Val::tuple([Val::Bool(true), Val::None]));
        }
        let scope_7 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
let upd = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = 'ready' WHERE id = ? AND status IN ('todo', 'blocked')"), Val::tuple([task_id.clone()])])).await?;
if !equal(world, &world.get(&upd, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::tuple([Val::Bool(false), { let mut shown_9 = String::new();
shown_9.push_str("task ");
shown_9 += &shown(world, &task_id, ' ', "").await?;
shown_9.push_str(" status changed during promotion");
Val::from(shown_9) }])));
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("promoted_manual"), { let new_10 = NewDict::default();
new_10.put(text("actor"), actor.clone());
new_10.put(text("reason"), reason.clone());
new_10.done() }])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([Val::Bool(true), Val::None]))
    })
}

/// `hermes_cli.kanban_db:_reclaim_dangling_run`
fn reclaim_dangling_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let statuses = locals.take("statuses");
        let now = locals.take("now");
        let note = locals.take("note");
        let placeholders = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &statuses).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        let stale = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str(
                                    "SELECT current_run_id FROM tasks WHERE id = ? AND status IN (",
                                );
                                shown_4 += &shown(world, &placeholders, ' ', "").await?;
                                shown_4.push_str(")");
                                Val::from(shown_4)
                            },
                            Val::tuple({
                                let mut all_5 = Vec::new();
                                all_5.push(task_id.clone());
                                all_5.extend(world.items(&statuses).await?);
                                all_5
                            }),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if world.is_true(&stale).await?
            && world
                .is_true(&item(world, &stale, &text("current_run_id")).await?)
                .await?
        {
            world.call(&conn, "execute", Args::new([text("\n            UPDATE task_runs\n               SET status = 'reclaimed', outcome = 'reclaimed',\n                   summary = COALESCE(summary, ?),\n                   ended_at = ?,\n                   claim_lock = NULL, claim_expires = NULL, worker_pid = NULL\n             WHERE id = ? AND ended_at IS NULL\n            "), Val::tuple([note.clone(), now.clone(), call(world, "builtins:int", Args::new([item(world, &stale, &text("current_run_id")).await?])).await?])])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:_landing_status_after_parents`
fn landing_status_after_parents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db:_parents_satisfied",
                        Args::new([conn.clone(), task_id.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                text("ready")
            } else {
                text("todo")
            },
        )
    })
}

/// `hermes_cli.kanban_db:unblock_task`
fn unblock_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let resume_status = if equal(world, &call(world, "hermes_cli.kanban_db:_task_status", Args::new([conn.clone(), task_id.clone()])).await?, &text("blocked")).await? { call(world, "hermes_cli.kanban_db:_resume_status_from_events", Args::new([conn.clone(), task_id.clone()])).await? } else { text("ready") };
call(world, "hermes_cli.kanban_db:_reclaim_dangling_run", Args::new([conn.clone(), task_id.clone()]).with("statuses", Val::tuple([text("blocked"), text("scheduled")])).with("now", now.clone()).with("note", text("invariant recovery on unblock"))).await?;
let landing_status = call(world, "hermes_cli.kanban_db:_landing_status_after_parents", Args::new([conn.clone(), task_id.clone()])).await?;
let new_status = if (equal(world, &landing_status, &text("ready")).await?) && (equal(world, &resume_status, &text("review")).await?) { text("review") } else { landing_status.clone() };
let cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ?, current_run_id = NULL, scheduled_until = NULL, consecutive_failures = 0, last_failure_error = NULL WHERE id = ? AND status IN ('blocked', 'scheduled')"), Val::tuple([new_status.clone(), task_id.clone()])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("unblocked"), if (!equal(world, &new_status, &text("ready")).await?) || (!equal(world, &resume_status, &text("ready")).await?) { { let new_3 = NewDict::default();
new_3.put(text("status"), new_status.clone());
new_3.put(text("resume_status"), resume_status.clone());
new_3.done() } } else { Val::None }])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:reopen_review_task`
fn reopen_review_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
call(world, "hermes_cli.kanban_db:_reclaim_dangling_run", Args::new([conn.clone(), task_id.clone()]).with("statuses", Val::tuple([text("review")])).with("now", now.clone()).with("note", text("invariant recovery on review reopen"))).await?;
let new_status = call(world, "hermes_cli.kanban_db:_landing_status_after_parents", Args::new([conn.clone(), task_id.clone()])).await?;
let review_event = call(world, "hermes_cli.kanban_db:_latest_event", Args::new([conn.clone(), task_id.clone(), text("review_requested")])).await?;
let handoff = call(world, "hermes_cli.kanban_db:_json_dict", Args::new([call(world, "hermes_cli.kanban_db:_row_get", Args::new([review_event.clone(), text("payload")])).await?])).await?;
let implementer = call(world, "hermes_cli.kanban_db:_nonblank_str", Args::new([world.call(&handoff, "get", Args::new([text("implementer")])).await?])).await?;
let params = Val::tuple({ let mut all_3 = Vec::new();
all_3.push(new_status.clone());
all_3.extend(world.items(&if world.is_true(&implementer).await? { Val::tuple([implementer.clone()]) } else { Val::tuple([]) }).await?);
all_3.push(task_id.clone());
all_3 });
let cur = world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("UPDATE tasks SET status = ?, current_run_id = NULL, claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL "), &if world.is_true(&implementer).await? { text(", assignee = ?") } else { text("") }).await?, &text(" WHERE id = ? AND status = 'review'")).await?, params.clone()])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
let payload = { let new_4 = NewDict::default();
new_4.put(text("status"), new_status.clone());
new_4.done() };
if world.is_true(&implementer).await? {
put_item(world, &payload, &text("implementer"), implementer.clone()).await?;
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("review_reopened"), if !equal(world, &payload, &{ let new_5 = NewDict::default();
new_5.put(text("status"), text("ready"));
new_5.done() }).await? { payload.clone() } else { Val::None }])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:invalidate_descendants_for_parent_reopen`
fn invalidate_descendants_for_parent_reopen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let author = locals.take("author");
        let caller_owns_txn = call(
            world,
            "builtins:bool",
            Args::new([world.get(&conn, "in_transaction").await?]),
        )
        .await?;
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let invalidated = list(vec![]);
        let terminations = list(vec![]);
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]).with("allow_nested", Val::Bool(true)),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let rows = world.call(&world.call(&conn, "execute", Args::new([text("\n            WITH RECURSIVE descendants(id) AS (\n                SELECT child_id FROM task_links WHERE parent_id = ?\n                UNION\n                SELECT l.child_id\n                FROM task_links l\n                JOIN descendants d ON d.id = l.parent_id\n            )\n            SELECT t.id, t.status, t.current_run_id, t.worker_pid, t.claim_lock, t.worker_started_at\n            FROM descendants d\n            JOIN tasks t ON t.id = d.id\n            ORDER BY t.id\n            "), Val::tuple([task_id.clone()])])).await?, "fetchall", Args::default()).await?;
let mut each_3 = Each::of(world, &rows).await?;
while let Some(thing_4) = each_3.next(world).await? {
let row = thing_4;
let previous_status = item(world, &row, &text("status")).await?;
if !contains(world, &set(world, vec![text("ready"), text("review"), text("running"), text("done")]).await?, &previous_status).await? {
continue;
}
let mut resume_status = text("ready");
let mut run_id = Val::None;
if equal(world, &previous_status, &text("review")).await? {
resume_status = text("review");
} else if equal(world, &previous_status, &text("running")).await? {
resume_status = call(world, "hermes_cli.kanban_db:_retry_status_for_run", Args::new([conn.clone(), item(world, &row, &text("id")).await?, item(world, &row, &text("current_run_id")).await?])).await?;
world.call(&terminations, "append", Args::new([Val::tuple([item(world, &row, &text("worker_pid")).await?, item(world, &row, &text("claim_lock")).await?, item(world, &row, &text("worker_started_at")).await?])])).await?;
run_id = call(world, "hermes_cli.kanban_db:_end_run", Args::new([conn.clone(), item(world, &row, &text("id")).await?]).with("outcome", text("reclaimed")).with("status", text("todo")).with("summary", { let mut shown_5 = String::new();
shown_5.push_str("ancestor ");
shown_5 += &shown(world, &task_id, ' ', "").await?;
shown_5.push_str(" reopened");
Val::from(shown_5) })).await?;
}
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = 'todo', completed_at = NULL, claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL, current_run_id = NULL, consecutive_failures = 0 WHERE id = ?"), Val::tuple([item(world, &row, &text("id")).await?])])).await?;
let entry = { let new_6 = NewDict::default();
new_6.put(text("id"), item(world, &row, &text("id")).await?);
new_6.put(text("prior_status"), previous_status.clone());
new_6.put(text("new_status"), text("todo"));
new_6.put(text("resume_status"), resume_status.clone());
new_6.done() };
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), item(world, &row, &text("id")).await?, text("descendant_invalidated"), { let new_7 = NewDict::default();
new_7.put(text("ancestor"), task_id.clone());
new_7.all(&{ let new_8 = NewDict::default();
let mut each_9 = Each::of(world, &world.call(&entry, "items", Args::default()).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let [part_11, part_12] = unpack(world, &thing_10).await?;
let k = part_11;
let v = part_12;
if !(!equal(world, &k, &text("id")).await?) { continue; }
new_8.put(k.clone(), v.clone());
}
new_8.done() }, world).await?;
new_7.done() }]).with("run_id", run_id.clone())).await?;
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), item(world, &row, &text("id")).await?, text("status"), { let new_13 = NewDict::default();
new_13.put(text("status"), text("todo"));
new_13.put(text("reason"), text("ancestor_reopened"));
new_13.put(text("parent"), task_id.clone());
new_13.put(text("previous_status"), previous_status.clone());
new_13.put(text("resume_status"), resume_status.clone());
new_13.done() }]).with("run_id", run_id.clone())).await?;
call(world, "hermes_cli.kanban_db:_insert_comment", Args::new([conn.clone(), item(world, &row, &text("id")).await?, author.clone(), { let mut shown_14 = String::new();
shown_14.push_str("Invalidated: ancestor ");
shown_14 += &shown(world, &task_id, ' ', "").await?;
shown_14.push_str(" was reopened; retracted from '");
shown_14 += &shown(world, &previous_status, ' ', "").await?;
shown_14.push_str("' to 'todo' (will resume via '");
shown_14 += &shown(world, &resume_status, ' ', "").await?;
shown_14.push_str("').");
Val::from(shown_14) }, now.clone()])).await?;
world.call(&invalidated, "append", Args::new([entry.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&caller_owns_txn).await? {
            let mut each_15 = Each::of(world, &terminations).await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let [part_17, part_18, part_19] = unpack(world, &thing_16).await?;
                let pid = part_17;
                let claim_lock = part_18;
                let started_at = part_19;
                call(
                    world,
                    "hermes_cli.kanban_db:_terminate_reclaimed_worker",
                    Args::new([pid.clone(), claim_lock.clone()])
                        .with("started_at", started_at.clone()),
                )
                .await?;
            }
        }
        Ok({
            let new_20 = NewDict::default();
            new_20.put(text("invalidated"), invalidated.clone());
            new_20.put(text("terminations"), terminations.clone());
            new_20.done()
        })
    })
}

/// `hermes_cli.kanban_db:specify_triage_task`
fn specify_triage_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let title = locals.take("title");
        let body = locals.take("body");
        let mut assignee = locals.take("assignee");
        let author = locals.take("author");
        if !title.is_none()
            && !(world
                .is_true(&world.call(&title, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("title cannot be blank")]),
                )
                .await?,
            )
            .await);
        }
        assignee = call(
            world,
            "hermes_cli.kanban_db:_canonical_assignee",
            Args::new([assignee.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let existing = world.call(&world.call(&conn, "execute", Args::new([text("SELECT title, body, assignee FROM tasks WHERE id = ? AND status = 'triage'"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if existing.is_none() {
return Ok(Flow::Return(Val::Bool(false)));
}
let sets = list(vec![text("status = 'todo'")]);
let params = list(vec![]);
let changed_fields = list(vec![]);
if !title.is_none() && (!equal(world, &world.call(&title, "strip", Args::default()).await?, &{ let first_3 = item(world, &existing, &text("title")).await?;
if world.is_true(&first_3).await? { first_3 } else { text("") } }).await?) {
world.call(&sets, "append", Args::new([text("title = ?")])).await?;
world.call(&params, "append", Args::new([world.call(&title, "strip", Args::default()).await?])).await?;
world.call(&changed_fields, "append", Args::new([text("title")])).await?;
}
if !body.is_none() && (!equal(world, &{ let first_4 = body.clone();
if world.is_true(&first_4).await? { first_4 } else { text("") } }, &{ let first_5 = item(world, &existing, &text("body")).await?;
if world.is_true(&first_5).await? { first_5 } else { text("") } }).await?) {
world.call(&sets, "append", Args::new([text("body = ?")])).await?;
world.call(&params, "append", Args::new([body.clone()])).await?;
world.call(&changed_fields, "append", Args::new([text("body")])).await?;
}
if !assignee.is_none() && (!equal(world, &assignee, &{ let first_6 = item(world, &existing, &text("assignee")).await?;
if world.is_true(&first_6).await? { first_6 } else { Val::None } }).await?) {
world.call(&sets, "append", Args::new([text("assignee = ?")])).await?;
world.call(&params, "append", Args::new([assignee.clone()])).await?;
world.call(&changed_fields, "append", Args::new([text("assignee")])).await?;
}
world.call(&params, "append", Args::new([task_id.clone()])).await?;
let cur = world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("UPDATE tasks SET ");
shown_7 += &shown(world, &world.call(&text(", "), "join", Args::new([sets.clone()])).await?, ' ', "").await?;
shown_7.push_str(" WHERE id = ? AND status = 'triage'");
Val::from(shown_7) }, call(world, "builtins:tuple", Args::new([params.clone()])).await?])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
if world.is_true(&changed_fields).await? && world.is_true(&author).await? && world.is_true(&world.call(&author, "strip", Args::default()).await?).await? {
call(world, "hermes_cli.kanban_db:_insert_comment", Args::new([conn.clone(), task_id.clone(), world.call(&author, "strip", Args::default()).await?, op(world, Op::Add, &op(world, Op::Add, &text("Specified — updated "), &world.call(&text(", "), "join", Args::new([changed_fields.clone()])).await?).await?, &text(" and promoted to todo.")).await?, call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await?])).await?;
}
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("specified"), if world.is_true(&changed_fields).await? { { let new_8 = NewDict::default();
new_8.put(text("changed_fields"), changed_fields.clone());
new_8.done() } } else { Val::None }])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.kanban_db:recompute_ready",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db:archive_task`
fn archive_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let signal_fn = locals.take("signal_fn");
        let mut was_running = Val::None;
        let mut prev_pid = Val::None;
        let mut prev_lock = Val::None;
        let mut prev_started = Val::None;
        let mut run_id = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, claim_lock, worker_pid, worker_started_at FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if !world.is_true(&row).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
was_running = Val::Bool(equal(world, &item(world, &row, &text("status")).await?, &text("running")).await?);
let [part_3, part_4, part_5] = unpack(world, &Val::tuple([item(world, &row, &text("worker_pid")).await?, item(world, &row, &text("claim_lock")).await?, item(world, &row, &text("worker_started_at")).await?])).await?;
prev_pid = part_3;
prev_lock = part_4;
prev_started = part_5;
let cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = 'archived',     claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL WHERE id = ? AND status != 'archived'"), Val::tuple([task_id.clone()])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
run_id = call(world, "hermes_cli.kanban_db:_end_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", text("reclaimed")).with("status", text("reclaimed")).with("summary", text("task archived with run still active"))).await?;
call(world, "hermes_cli.kanban_db:_append_event", Args::new([conn.clone(), task_id.clone(), text("archived"), Val::None]).with("run_id", run_id.clone())).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&was_running).await? {
            let termination = call(
                world,
                "hermes_cli.kanban_db:_terminate_reclaimed_worker",
                Args::new([prev_pid.clone(), prev_lock.clone()])
                    .with("signal_fn", signal_fn.clone())
                    .with("started_at", prev_started.clone()),
            )
            .await?;
            let scope_6 = call(
                world,
                "hermes_cli.kanban_db:write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                call(
                    world,
                    "hermes_cli.kanban_db:_append_event",
                    Args::new([
                        conn.clone(),
                        task_id.clone(),
                        text("archive_worker_termination"),
                        termination.clone(),
                    ])
                    .with("run_id", run_id.clone()),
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
        call(
            world,
            "hermes_cli.kanban_db:recompute_ready",
            Args::new([conn.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.kanban_db:_cleanup_workspace",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db:_delete_task_relations`
fn delete_task_relations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM task_links WHERE parent_id = ? OR child_id = ?"),
                    Val::tuple([task_id.clone(), task_id.clone()]),
                ]),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("task_comments"),
                text("task_events"),
                text("task_runs"),
                text("kanban_notify_subs"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let table = thing_2;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str("DELETE FROM ");
                            shown_3 += &shown(world, &table, ' ', "").await?;
                            shown_3.push_str(" WHERE task_id = ?");
                            Val::from(shown_3)
                        },
                        Val::tuple([task_id.clone()]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:delete_archived_task`
fn delete_archived_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !equal(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db:_task_status",
                    Args::new([conn.clone(), task_id.clone()]),
                )
                .await?,
                &text("archived"),
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            call(
                world,
                "hermes_cli.kanban_db:_delete_task_relations",
                Args::new([conn.clone(), task_id.clone()]),
            )
            .await?;
            let cur = world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM tasks WHERE id = ?"),
                        Val::tuple([task_id.clone()]),
                    ]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(
                equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await?,
            )));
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

/// `hermes_cli.kanban_db:delete_task`
fn delete_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let cur = world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM tasks WHERE id = ?"),
                        Val::tuple([task_id.clone()]),
                    ]),
                )
                .await?;
            if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            call(
                world,
                "hermes_cli.kanban_db:_delete_task_relations",
                Args::new([conn.clone(), task_id.clone()]),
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
        call(
            world,
            "hermes_cli.kanban_db:recompute_ready",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db:build_worker_context`
fn build_worker_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let task = call(
            world,
            "hermes_cli.kanban_db:get_task",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if !world.is_true(&task).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown task ");
                        shown_1 += &shown(world, &task_id, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let ctx_attachments = world
            .look_up("hermes_cli.kanban_db_context:_ctx_attachments")
            .await?;
        let ctx_comments = world
            .look_up("hermes_cli.kanban_db_context:_ctx_comments")
            .await?;
        let ctx_header = world
            .look_up("hermes_cli.kanban_db_context:_ctx_header")
            .await?;
        let ctx_parent_results = world
            .look_up("hermes_cli.kanban_db_context:_ctx_parent_results")
            .await?;
        let ctx_prior_attempts = world
            .look_up("hermes_cli.kanban_db_context:_ctx_prior_attempts")
            .await?;
        let ctx_role_history = world
            .look_up("hermes_cli.kanban_db_context:_ctx_role_history")
            .await?;
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let lines = list(vec![]);
        world
            .call(
                &ctx_header,
                "__call__",
                Args::new([lines.clone(), task.clone()]),
            )
            .await?;
        world
            .call(
                &ctx_attachments,
                "__call__",
                Args::new([
                    lines.clone(),
                    call(
                        world,
                        "hermes_cli.kanban_db:list_attachments",
                        Args::new([conn.clone(), task_id.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
        world
            .call(
                &ctx_prior_attempts,
                "__call__",
                Args::new([lines.clone(), conn.clone(), task_id.clone(), now.clone()]),
            )
            .await?;
        world
            .call(
                &ctx_parent_results,
                "__call__",
                Args::new([lines.clone(), conn.clone(), task_id.clone(), now.clone()]),
            )
            .await?;
        world
            .call(
                &ctx_role_history,
                "__call__",
                Args::new([lines.clone(), conn.clone(), task.clone(), now.clone()]),
            )
            .await?;
        world
            .call(
                &ctx_comments,
                "__call__",
                Args::new([
                    lines.clone(),
                    call(
                        world,
                        "hermes_cli.kanban_db:list_comments",
                        Args::new([conn.clone(), task_id.clone()]),
                    )
                    .await?,
                    now.clone(),
                ]),
            )
            .await?;
        op(
            world,
            Op::Add,
            &world
                .call(
                    &world
                        .call(&text("\n"), "join", Args::new([lines.clone()]))
                        .await?,
                    "rstrip",
                    Args::default(),
                )
                .await?,
            &text("\n"),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:board_stats`
fn board_stats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let by_status = NewDict::default().done();
        let mut each_1 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT status, COUNT(*) AS n FROM tasks WHERE status != 'archived' GROUP BY status")])).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let new_3 = call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("n")).await?]),
            )
            .await?;
            put_item(
                world,
                &by_status,
                &item(world, &row, &text("status")).await?,
                new_3,
            )
            .await?;
        }
        let by_assignee = call(
            world,
            "hermes_cli.kanban_db:_counts_by_assignee",
            Args::new([conn.clone()]),
        )
        .await?;
        let oldest_row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text(
                            "SELECT MIN(created_at) AS ts FROM tasks WHERE status = 'ready'",
                        )]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let oldest_ready_age = if world.is_true(&oldest_row).await?
            && (!item(world, &oldest_row, &text("ts")).await?.is_none())
        {
            op(
                world,
                Op::Sub,
                &now,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &oldest_row, &text("ts")).await?]),
                )
                .await?,
            )
            .await?
        } else {
            Val::None
        };
        Ok({
            let new_4 = NewDict::default();
            new_4.put(text("by_status"), by_status.clone());
            new_4.put(text("by_assignee"), by_assignee.clone());
            new_4.put(text("oldest_ready_age_seconds"), oldest_ready_age.clone());
            new_4.put(text("now"), now.clone());
            new_4.done()
        })
    })
}

/// `hermes_cli.kanban_db:_counts_by_assignee`
fn counts_by_assignee(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let counts = NewDict::default().done();
        let mut each_1 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT assignee, status, COUNT(*) AS n FROM tasks WHERE status != 'archived' AND assignee IS NOT NULL GROUP BY assignee, status")])).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let new_3 = call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("n")).await?]),
            )
            .await?;
            put_item(
                world,
                &world
                    .call(
                        &counts,
                        "setdefault",
                        Args::new([
                            item(world, &row, &text("assignee")).await?,
                            NewDict::default().done(),
                        ]),
                    )
                    .await?,
                &item(world, &row, &text("status")).await?,
                new_3,
            )
            .await?;
        }
        Ok(counts.clone())
    })
}

/// `hermes_cli.kanban_db:_to_epoch`
fn to_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let val = locals.take("val");
        if val.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(
                &val,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
            )
            .await?
        {
            return call(world, "builtins:int", Args::new([val.clone()])).await;
        }
        let s = world
            .call(
                &call(world, "builtins:str", Args::new([val.clone()])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&s).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "builtins:int", Args::new([s.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            let datetime = world.look_up("datetime:datetime").await?;
            let dt = world
                .call(&datetime, "fromisoformat", Args::new([s.clone()]))
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([world.call(&dt, "timestamp", Args::default()).await?]),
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
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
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
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db:task_age`
fn task_age(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world.get(&task, "created_at").await?,
                world.get(&task, "started_at").await?,
                world.get(&task, "completed_at").await?,
            ]),
        )
        .await?;
        let c = part_1;
        let s = part_2;
        let co = part_3;
        let mut base = Val::None;
        Ok({
            let new_4 = NewDict::default();
            new_4.put(
                text("created_age_seconds"),
                if !c.is_none() {
                    op(world, Op::Sub, &now, &c).await?
                } else {
                    Val::None
                },
            );
            new_4.put(
                text("started_age_seconds"),
                if !s.is_none() {
                    op(world, Op::Sub, &now, &s).await?
                } else {
                    Val::None
                },
            );
            new_4.put(
                text("time_to_complete_seconds"),
                if !co.is_none()
                    && (!{
                        base = if !s.is_none() { s.clone() } else { c.clone() };
                        base.clone()
                    }
                    .is_none())
                {
                    op(world, Op::Sub, &co, &base).await?
                } else {
                    Val::None
                },
            );
            new_4.done()
        })
    })
}

/// `hermes_cli.kanban_db:_retention_seconds`
fn retention_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut older_than_seconds = locals.take("older_than_seconds");
        older_than_seconds = call(
            world,
            "builtins:int",
            Args::new([older_than_seconds.clone()]),
        )
        .await?;
        if ordered(
            world,
            &older_than_seconds,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("older_than_seconds must be >= 0, got ");
                        shown_1 += &shown(world, &older_than_seconds, 'r', "").await?;
                        shown_1.push_str(": a negative retention selects everything.");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(older_than_seconds.clone())
    })
}

/// `hermes_cli.kanban_db:gc_events`
fn gc_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let older_than_seconds = locals.take("older_than_seconds");
        let cutoff = op(
            world,
            Op::Sub,
            &call(
                world,
                "builtins:int",
                Args::new([call(world, "time:time", Args::default()).await?]),
            )
            .await?,
            &call(
                world,
                "hermes_cli.kanban_db:_retention_seconds",
                Args::new([older_than_seconds.clone()]),
            )
            .await?,
        )
        .await?;
        let mut cur = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.kanban_db:write_txn",
            Args::new([conn.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
cur = world.call(&conn, "execute", Args::new([text("DELETE FROM task_events WHERE created_at < ? AND kind != 'decomposed' AND task_id IN (SELECT id FROM tasks WHERE status IN ('done', 'archived'))"), Val::tuple([cutoff.clone()])])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:int",
            Args::new([{
                let first_3 = world.get(&cur, "rowcount").await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:gc_worker_logs`
fn gc_worker_logs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut older_than_seconds = locals.take("older_than_seconds");
        let board = locals.take("board");
        older_than_seconds = call(
            world,
            "hermes_cli.kanban_db:_retention_seconds",
            Args::new([older_than_seconds.clone()]),
        )
        .await?;
        let log_dir = call(
            world,
            "hermes_cli.kanban_db:worker_logs_dir",
            Args::default().with("board", board.clone()),
        )
        .await?;
        if !(world
            .is_true(&world.call(&log_dir, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Int(0));
        }
        call(
            world,
            "hermes_cli.kanban_db:unlink_files_older_than",
            Args::new([log_dir.clone(), text("*"), older_than_seconds.clone()]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db:worker_log_path`
fn worker_log_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let board = locals.take("board");
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.kanban_db:worker_logs_dir",
                Args::default().with("board", board.clone()),
            )
            .await?,
            &{
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &task_id, ' ', "").await?;
                shown_1.push_str(".log");
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.kanban_db:read_worker_log`
fn read_worker_log(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let tail_bytes = locals.take("tail_bytes");
        let board = locals.take("board");
        let path = call(
            world,
            "hermes_cli.kanban_db:worker_log_path",
            Args::new([task_id.clone()]).with("board", board.clone()),
        )
        .await?;
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            if tail_bytes.is_none() {
                return Ok(Flow::Return(
                    world
                        .call(
                            &path,
                            "read_text",
                            Args::default()
                                .with("encoding", text("utf-8-sig"))
                                .with("errors", text("replace")),
                        )
                        .await?,
                ));
            }
            let size = world
                .get(
                    &world.call(&path, "stat", Args::default()).await?,
                    "st_size",
                )
                .await?;
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("rb")]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let f = entered_4;
                if ordered(world, &size, &tail_bytes, std::cmp::Ordering::is_gt).await? {
                    world
                        .call(
                            &f,
                            "seek",
                            Args::new([op(world, Op::Sub, &size, &tail_bytes).await?]),
                        )
                        .await?;
                    let probe = world.call(&f, "tell", Args::default()).await?;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &world.call(&f, "readline", Args::default()).await?,
                                    "endswith",
                                    Args::new([Val::from(vec![10])]),
                                )
                                .await?,
                        )
                        .await?)
                        && (ordered(
                            world,
                            &world.call(&f, "tell", Args::default()).await?,
                            &size,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?)
                    {
                        world.call(&f, "seek", Args::new([probe.clone()])).await?;
                    }
                }
                return Ok(Flow::Return(
                    world
                        .call(
                            &world.call(&f, "read", Args::default()).await?,
                            "decode",
                            Args::new([text("utf-8")]).with("errors", text("replace")),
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
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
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

/// `hermes_cli.kanban_db:list_profiles_on_disk`
fn list_profiles_on_disk(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut default_root = Val::None;
        let mut profiles_dir = Val::None;
        let mut done_1 = block(async {
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            default_root = world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?;
            profiles_dir = op(world, Op::Div, &default_root, &text("profiles")).await?;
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
        let names = call(world, "builtins:set", Args::default()).await?;
        if world
            .is_true(&world.call(&default_root, "exists", Args::default()).await?)
            .await?
        {
            world
                .call(&names, "add", Args::new([text("default")]))
                .await?;
        }
        if world
            .is_true(&world.call(&profiles_dir, "is_dir", Args::default()).await?)
            .await?
        {
            let mut done_3 = block(async {
                world
                    .call(
                        &names,
                        "update",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(
                                world,
                                &world
                                    .call(&profiles_dir, "iterdir", Args::default())
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let e = thing_6;
                                if !(world
                                    .is_true(&world.call(&e, "is_dir", Args::default()).await?)
                                    .await?
                                    && world
                                        .is_true(
                                            &world
                                                .call(
                                                    &op(world, Op::Div, &e, &text("config.yaml"))
                                                        .await?,
                                                    "is_file",
                                                    Args::default(),
                                                )
                                                .await?,
                                        )
                                        .await?)
                                {
                                    continue;
                                }
                                all_4.push(world.get(&e, "name").await?);
                            }
                            all_4
                        })]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        call(world, "builtins:sorted", Args::new([names.clone()])).await
    })
}

/// `hermes_cli.kanban_db:known_assignees`
fn known_assignees(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let on_disk = call(
            world,
            "builtins:set",
            Args::new([call(
                world,
                "hermes_cli.kanban_db:list_profiles_on_disk",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        let counts = call(
            world,
            "hermes_cli.kanban_db:_counts_by_assignee",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([op(
                        world,
                        Op::Or,
                        &on_disk,
                        &call(world, "builtins:set", Args::new([counts.clone()])).await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let name = thing_3;
                all_1.push({
                    let new_4 = NewDict::default();
                    new_4.put(text("name"), name.clone());
                    new_4.put(
                        text("on_disk"),
                        Val::Bool(contains(world, &on_disk, &name).await?),
                    );
                    new_4.put(
                        text("counts"),
                        world
                            .call(
                                &counts,
                                "get",
                                Args::new([name.clone(), NewDict::default().done()]),
                            )
                            .await?,
                    );
                    new_4.done()
                });
            }
            all_1
        }))
    })
}

/// `hermes_cli.kanban_db:list_runs`
fn list_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let include_active = locals.take("include_active");
        let state_type = locals.take("state_type");
        let state_name = locals.take("state_name");
        if world
            .is_true(
                &op(
                    world,
                    Op::Xor,
                    &Val::Bool(state_type.is_none()),
                    &Val::Bool(state_name.is_none()),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "state_type and state_name must both be set or both omitted",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if !state_type.is_none()
            && (!contains(
                world,
                &Val::tuple([text("status"), text("outcome")]),
                &state_type,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("state_type must be 'status' or 'outcome'")]),
                )
                .await?,
            )
            .await);
        }
        let mut q = text("SELECT * FROM task_runs WHERE task_id = ?");
        let params = list(vec![task_id.clone()]);
        if !world.is_true(&include_active).await? {
            q = change(world, Op::Add, &q, &text(" AND ended_at IS NOT NULL")).await?;
        }
        if !state_type.is_none() {
            q = change(world, Op::Add, &q, &{
                let mut shown_1 = String::new();
                shown_1.push_str(" AND ");
                shown_1 += &shown(world, &state_type, ' ', "").await?;
                shown_1.push_str(" = ?");
                Val::from(shown_1)
            })
            .await?;
            world
                .call(&params, "append", Args::new([state_name.clone()]))
                .await?;
        }
        q = change(
            world,
            Op::Add,
            &q,
            &text(" ORDER BY started_at ASC, id ASC"),
        )
        .await?;
        let rows = world
            .call(
                &world
                    .call(&conn, "execute", Args::new([q.clone(), params.clone()]))
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                all_2.push(
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db:Run").await?,
                            "from_row",
                            Args::new([r.clone()]),
                        )
                        .await?,
                );
            }
            all_2
        }))
    })
}

/// `hermes_cli.kanban_db:get_run`
fn get_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let run_id = locals.take("run_id");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM task_runs WHERE id = ?"),
                            Val::tuple([
                                call(world, "builtins:int", Args::new([run_id.clone()])).await?
                            ]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db:Run").await?,
                    "from_row",
                    Args::new([row.clone()]),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_db:latest_run`
fn latest_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM task_runs WHERE task_id = ? ORDER BY started_at DESC, id DESC LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        Ok(if world.is_true(&row).await? {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db:Run").await?,
                    "from_row",
                    Args::new([row.clone()]),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_db:latest_summary`
fn latest_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT summary FROM task_runs WHERE task_id = ? AND summary IS NOT NULL AND summary != '' ORDER BY COALESCE(ended_at, started_at) DESC, id DESC LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &text("summary")).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_db:latest_summaries`
fn latest_summaries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_ids = locals.take("task_ids");
        let ids = call(world, "builtins:list", Args::new([task_ids.clone()])).await?;
        if !world.is_true(&ids).await? {
            return Ok(NewDict::default().done());
        }
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &ids).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("\n        SELECT task_id, summary FROM (\n            SELECT task_id, summary,\n                   ROW_NUMBER() OVER (\n                       PARTITION BY task_id\n                       ORDER BY COALESCE(ended_at, started_at) DESC, id DESC\n                   ) AS rn\n              FROM task_runs\n             WHERE task_id IN (");
shown_4 += &shown(world, &placeholders, ' ', "").await?;
shown_4.push_str(")\n               AND summary IS NOT NULL AND summary != ''\n        ) WHERE rn = 1\n        ");
Val::from(shown_4) }, ids.clone()])).await?, "fetchall", Args::default()).await?;
        Ok({
            let new_5 = NewDict::default();
            let mut each_6 = Each::of(world, &rows).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let r = thing_7;
                new_5.put(
                    item(world, &r, &text("task_id")).await?,
                    item(world, &r, &text("summary")).await?,
                );
            }
            new_5.done()
        })
    })
}

/// `hermes_cli.kanban_db:current_run_started_ats`
fn current_run_started_ats(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_ids = locals.take("task_ids");
        let ids = call(world, "builtins:list", Args::new([task_ids.clone()])).await?;
        if !world.is_true(&ids).await? {
            return Ok(NewDict::default().done());
        }
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &ids).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SELECT t.id AS task_id, r.started_at AS started_at FROM tasks t JOIN task_runs r ON r.id = t.current_run_id WHERE t.id IN (");
shown_4 += &shown(world, &placeholders, ' ', "").await?;
shown_4.push_str(")");
Val::from(shown_4) }, ids.clone()])).await?, "fetchall", Args::default()).await?;
        Ok({
            let new_5 = NewDict::default();
            let mut each_6 = Each::of(world, &rows).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let r = thing_7;
                new_5.put(
                    item(world, &r, &text("task_id")).await?,
                    item(world, &r, &text("started_at")).await?,
                );
            }
            new_5.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_db:_lossy_text", lossy_text),
    code!("hermes_cli.kanban_db:_row_get", row_get),
    code!("hermes_cli.kanban_db:_json_or", json_or),
    code!("hermes_cli.kanban_db:_json_dict", json_dict),
    code!("hermes_cli.kanban_db:_env_int", env_int),
    code!("hermes_cli.kanban_db:_git_out", git_out),
    code!(
        "hermes_cli.kanban_db:normalize_reasoning_effort",
        normalize_reasoning_effort
    ),
    code!(
        "hermes_cli.kanban_db:_assert_not_delegated_child_mutation",
        assert_not_delegated_child_mutation
    ),
    code!(
        "hermes_cli.kanban_db:_fire_kanban_lifecycle_hook",
        fire_kanban_lifecycle_hook
    ),
    code!("hermes_cli.kanban_db:_fire_task_hook", fire_task_hook),
    code!("hermes_cli.kanban_db:_hook_profile_name", hook_profile_name),
    code!(
        "hermes_cli.kanban_db:_kanban_observer_consumed",
        kanban_observer_consumed
    ),
    code!(
        "hermes_cli.kanban_db:_fire_worker_spawned_hook",
        fire_worker_spawned_hook
    ),
    code!(
        "hermes_cli.kanban_db:notify_task_updated",
        notify_task_updated
    ),
    code!(
        "hermes_cli.kanban_db:_fire_dispatch_tick_hook",
        fire_dispatch_tick_hook
    ),
    code!(
        "hermes_cli.kanban_db:_resolve_claim_ttl_seconds",
        resolve_claim_ttl_seconds
    ),
    code!(
        "hermes_cli.kanban_db:_resolve_crash_grace_seconds",
        resolve_crash_grace_seconds
    ),
    code!(
        "hermes_cli.kanban_db:_resolve_rate_limit_cooldown_seconds",
        resolve_rate_limit_cooldown_seconds
    ),
    code!(
        "hermes_cli.kanban_db:pin_first_board_resolution",
        pin_first_board_resolution
    ),
    code!(
        "hermes_cli.kanban_db:scoped_current_board",
        scoped_current_board
    ),
    code!(
        "hermes_cli.kanban_db:_normalize_board_slug",
        normalize_board_slug
    ),
    code!("hermes_cli.kanban_db:_slug_or_default", slug_or_default),
    code!("hermes_cli.kanban_db:_require_slug", require_slug),
    code!("hermes_cli.kanban_db:kanban_home", kanban_home),
    code!("hermes_cli.kanban_db:boards_root", boards_root),
    code!(
        "hermes_cli.kanban_db:current_board_path",
        current_board_path
    ),
    code!("hermes_cli.kanban_db:get_current_board", get_current_board),
    code!("hermes_cli.kanban_db:set_current_board", set_current_board),
    code!(
        "hermes_cli.kanban_db:clear_current_board",
        clear_current_board
    ),
    code!("hermes_cli.kanban_db:board_dir", board_dir),
    code!("hermes_cli.kanban_db:board_exists", board_exists),
    code!(
        "hermes_cli.kanban_db:_explicit_board_slug",
        explicit_board_slug
    ),
    code!(
        "hermes_cli.kanban_db:_explicit_board_intent_pinned",
        explicit_board_intent_pinned
    ),
    code!("hermes_cli.kanban_db:_board_path", board_path),
    code!("hermes_cli.kanban_db:kanban_db_path", kanban_db_path),
    code!("hermes_cli.kanban_db:workspaces_root", workspaces_root),
    code!("hermes_cli.kanban_db:attachments_root", attachments_root),
    code!(
        "hermes_cli.kanban_db:task_attachments_dir",
        task_attachments_dir
    ),
    code!("hermes_cli.kanban_db:worker_logs_dir", worker_logs_dir),
    code!("hermes_cli.kanban_db:Task.from_row", task_from_row),
    code!("hermes_cli.kanban_db:Run.from_row", run_from_row),
    code!("hermes_cli.kanban_db:Comment.from_row", comment_from_row),
    code!(
        "hermes_cli.kanban_db:Attachment.from_row",
        attachment_from_row
    ),
    code!("hermes_cli.kanban_db:Event.from_row", event_from_row),
    code!("hermes_cli.kanban_db:_new_task_id", new_task_id),
    code!("hermes_cli.kanban_db:_claimer_id", claimer_id),
    code!("hermes_cli.kanban_db:_host_prefix", host_prefix),
    code!(
        "hermes_cli.kanban_db:_validate_model_override",
        validate_model_override
    ),
    code!(
        "hermes_cli.kanban_db:_canonical_assignee",
        canonical_assignee
    ),
    code!(
        "hermes_cli.kanban_db:_resolve_project_link",
        resolve_project_link
    ),
    code!(
        "hermes_cli.kanban_db:_normalize_task_skills",
        normalize_task_skills
    ),
    code!("hermes_cli.kanban_db:create_task", create_task),
    code!("hermes_cli.kanban_db:_board_meta_for", board_meta_for),
    code!(
        "hermes_cli.kanban_db:_project_branch_name",
        project_branch_name
    ),
    code!("hermes_cli.kanban_db:_link", link),
    code!("hermes_cli.kanban_db:_missing_task_ids", missing_task_ids),
    code!(
        "hermes_cli.kanban_db:_inherit_notify_subs",
        inherit_notify_subs
    ),
    code!("hermes_cli.kanban_db:get_task", get_task),
    code!("hermes_cli.kanban_db:list_tasks", list_tasks),
    code!("hermes_cli.kanban_db:assign_task", assign_task),
    code!(
        "hermes_cli.kanban_db:set_model_override",
        set_model_override
    ),
    code!("hermes_cli.kanban_db:_set_task_override", set_task_override),
    code!(
        "hermes_cli.kanban_db:set_reasoning_effort",
        set_reasoning_effort
    ),
    code!("hermes_cli.kanban_db:link_tasks", link_tasks),
    code!("hermes_cli.kanban_db:_would_cycle", would_cycle),
    code!("hermes_cli.kanban_db:unlink_tasks", unlink_tasks),
    code!("hermes_cli.kanban_db:_linked_ids", linked_ids),
    code!("hermes_cli.kanban_db:parent_ids", parent_ids),
    code!("hermes_cli.kanban_db:child_ids", child_ids),
    code!(
        "hermes_cli.kanban_db:task_graph_contexts",
        task_graph_contexts
    ),
    code!(
        "hermes_cli.kanban_db:task_graph_context",
        task_graph_context
    ),
    code!("hermes_cli.kanban_db:add_comment", add_comment),
    code!("hermes_cli.kanban_db:_require_task", require_task),
    code!("hermes_cli.kanban_db:_task_rows", task_rows),
    code!("hermes_cli.kanban_db:list_comments", list_comments),
    code!(
        "hermes_cli.kanban_db:list_comments_after",
        list_comments_after
    ),
    code!(
        "hermes_cli.kanban_db:_safe_attachment_name",
        safe_attachment_name
    ),
    code!(
        "hermes_cli.kanban_db:_collision_free_path",
        collision_free_path
    ),
    code!(
        "hermes_cli.kanban_db:store_attachment_bytes",
        store_attachment_bytes
    ),
    code!("hermes_cli.kanban_db:add_attachment", add_attachment),
    code!("hermes_cli.kanban_db:list_attachments", list_attachments),
    code!("hermes_cli.kanban_db:get_attachment", get_attachment),
    code!("hermes_cli.kanban_db:delete_attachment", delete_attachment),
    code!("hermes_cli.kanban_db:list_events", list_events),
    code!("hermes_cli.kanban_db:_insert_comment", insert_comment),
    code!("hermes_cli.kanban_db:_append_event", append_event),
    code!("hermes_cli.kanban_db:_end_run", end_run),
    code!("hermes_cli.kanban_db:_first_line", first_line),
    code!("hermes_cli.kanban_db:_opt_int", opt_int),
    code!("hermes_cli.kanban_db:_json_or_null", json_or_null),
    code!("hermes_cli.kanban_db:_task_status", task_status),
    code!("hermes_cli.kanban_db:_current_run_id", current_run_id),
    code!(
        "hermes_cli.kanban_db:_end_or_synthesize_run",
        end_or_synthesize_run
    ),
    code!(
        "hermes_cli.kanban_db:_synthesize_ended_run",
        synthesize_ended_run
    ),
    code!("hermes_cli.kanban_db:_has_sticky_block", has_sticky_block),
    code!("hermes_cli.kanban_db:_latest_event", latest_event),
    code!(
        "hermes_cli.kanban_db:_resume_status_from_events",
        resume_status_from_events
    ),
    code!("hermes_cli.kanban_db:recompute_ready", recompute_ready),
    code!("hermes_cli.kanban_db:_parents_satisfied", parents_satisfied),
    code!(
        "hermes_cli.kanban_db:unsatisfied_parents",
        unsatisfied_parents
    ),
    code!(
        "hermes_cli.kanban_db:_claim_and_open_run",
        claim_and_open_run
    ),
    code!("hermes_cli.kanban_db:claim_task", claim_task),
    code!("hermes_cli.kanban_db:claim_review_task", claim_review_task),
    code!(
        "hermes_cli.kanban_db:_retry_status_for_run",
        retry_status_for_run
    ),
    code!("hermes_cli.kanban_db:goal_run_status", goal_run_status),
    code!("hermes_cli.kanban_db:heartbeat_claim", heartbeat_claim),
    code!("hermes_cli.kanban_db:_extend_run_claim", extend_run_claim),
    code!(
        "hermes_cli.kanban_db:release_stale_claims",
        release_stale_claims
    ),
    code!("hermes_cli.kanban_db:_record_reclaim", record_reclaim),
    code!(
        "hermes_cli.kanban_db:_extend_live_stale_claim",
        extend_live_stale_claim
    ),
    code!("hermes_cli.kanban_db:reclaim_task", reclaim_task),
    code!("hermes_cli.kanban_db:reassign_task", reassign_task),
    code!(
        "hermes_cli.kanban_db:_verify_created_cards",
        verify_created_cards
    ),
    code!(
        "hermes_cli.kanban_db:_scan_prose_for_phantom_ids",
        scan_prose_for_phantom_ids
    ),
    code!(
        "hermes_cli.kanban_db:HallucinatedCardsError.__init__",
        hallucinated_cards_error_init
    ),
    code!(
        "hermes_cli.kanban_db:EmptyCompletionError.__init__",
        empty_completion_error_init
    ),
    code!(
        "hermes_cli.kanban_db:LiveClaimError.__init__",
        live_claim_error_init
    ),
    code!("hermes_cli.kanban_db:_claim_is_live", claim_is_live),
    code!("hermes_cli.kanban_db:complete_task", complete_task),
    code!(
        "hermes_cli.kanban_db:_gate_created_cards",
        gate_created_cards
    ),
    code!("hermes_cli.kanban_db:_substantive_text", substantive_text),
    code!(
        "hermes_cli.kanban_db:_gate_empty_completion",
        gate_empty_completion
    ),
    code!(
        "hermes_cli.kanban_db:_stage_completion_artifacts",
        stage_completion_artifacts
    ),
    code!(
        "hermes_cli.kanban_db:_cleaned_artifact_paths",
        cleaned_artifact_paths
    ),
    code!(
        "hermes_cli.kanban_db:_completed_event_payload",
        completed_event_payload
    ),
    code!(
        "hermes_cli.kanban_db:_flag_phantom_prose_refs",
        flag_phantom_prose_refs
    ),
    code!(
        "hermes_cli.kanban_db:_merge_completion_prose_artifacts",
        merge_completion_prose_artifacts
    ),
    code!(
        "hermes_cli.kanban_db:_persist_scratch_completion_artifacts",
        persist_scratch_completion_artifacts
    ),
    code!(
        "hermes_cli.kanban_db:_discard_staged_copies",
        discard_staged_copies
    ),
    code!("hermes_cli.kanban_db:_copy_capped", copy_capped),
    code!(
        "hermes_cli.kanban_db:_insert_completion_attachment",
        insert_completion_attachment
    ),
    code!(
        "hermes_cli.kanban_db:_unique_attachment_path",
        unique_attachment_path
    ),
    code!("hermes_cli.kanban_db:edit_task", edit_task),
    code!("hermes_cli.kanban_db:block_task", block_task),
    code!("hermes_cli.kanban_db:_route_block", route_block),
    code!(
        "hermes_cli.kanban_db:redact_review_value",
        redact_review_value
    ),
    code!("hermes_cli.kanban_db:request_review", request_review),
    code!("hermes_cli.kanban_db:_prior_reviewer", prior_reviewer),
    code!("hermes_cli.kanban_db:_nonblank_str", nonblank_str),
    code!("hermes_cli.kanban_db:request_changes", request_changes),
    code!("hermes_cli.kanban_db:promote_task", promote_task),
    code!(
        "hermes_cli.kanban_db:_reclaim_dangling_run",
        reclaim_dangling_run
    ),
    code!(
        "hermes_cli.kanban_db:_landing_status_after_parents",
        landing_status_after_parents
    ),
    code!("hermes_cli.kanban_db:unblock_task", unblock_task),
    code!(
        "hermes_cli.kanban_db:reopen_review_task",
        reopen_review_task
    ),
    code!(
        "hermes_cli.kanban_db:invalidate_descendants_for_parent_reopen",
        invalidate_descendants_for_parent_reopen
    ),
    code!(
        "hermes_cli.kanban_db:specify_triage_task",
        specify_triage_task
    ),
    code!("hermes_cli.kanban_db:archive_task", archive_task),
    code!(
        "hermes_cli.kanban_db:_delete_task_relations",
        delete_task_relations
    ),
    code!(
        "hermes_cli.kanban_db:delete_archived_task",
        delete_archived_task
    ),
    code!("hermes_cli.kanban_db:delete_task", delete_task),
    code!(
        "hermes_cli.kanban_db:build_worker_context",
        build_worker_context
    ),
    code!("hermes_cli.kanban_db:board_stats", board_stats),
    code!(
        "hermes_cli.kanban_db:_counts_by_assignee",
        counts_by_assignee
    ),
    code!("hermes_cli.kanban_db:_to_epoch", to_epoch),
    code!("hermes_cli.kanban_db:task_age", task_age),
    code!("hermes_cli.kanban_db:_retention_seconds", retention_seconds),
    code!("hermes_cli.kanban_db:gc_events", gc_events),
    code!("hermes_cli.kanban_db:gc_worker_logs", gc_worker_logs),
    code!("hermes_cli.kanban_db:worker_log_path", worker_log_path),
    code!("hermes_cli.kanban_db:read_worker_log", read_worker_log),
    code!(
        "hermes_cli.kanban_db:list_profiles_on_disk",
        list_profiles_on_disk
    ),
    code!("hermes_cli.kanban_db:known_assignees", known_assignees),
    code!("hermes_cli.kanban_db:list_runs", list_runs),
    code!("hermes_cli.kanban_db:get_run", get_run),
    code!("hermes_cli.kanban_db:latest_run", latest_run),
    code!("hermes_cli.kanban_db:latest_summary", latest_summary),
    code!("hermes_cli.kanban_db:latest_summaries", latest_summaries),
    code!(
        "hermes_cli.kanban_db:current_run_started_ats",
        current_run_started_ats
    ),
];
