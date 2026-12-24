//! `hermes_cli.kanban_owner_recovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_owner_recovery:_owner_receipt`
fn owner_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let marker = world.call(&world.call(&conn, "execute", Args::new([text("SELECT e.payload FROM task_events e JOIN tasks t ON t.current_run_id=e.run_id WHERE t.id=? AND e.task_id=t.id AND e.kind='owner_admitted' ORDER BY e.id DESC LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if marker.is_none() {
            return Ok(Val::None);
        }
        let mut receipt = Val::None;
        let mut done_1 = block(async {
            receipt = call(
                world,
                "json:loads",
                Args::new([item(world, &marker, &text("payload")).await?]),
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
                    world.name("builtins:TypeError")?,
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
        Ok(
            if world
                .is_instance(&receipt, &world.name("builtins:dict")?)
                .await?
            {
                receipt.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.kanban_owner_recovery:_admission_row`
fn admission_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        if !world.is_true(&receipt).await? {
            return Ok(Val::None);
        }
        let store_failures = world
            .look_up("persistence.core.errors:STORE_FAILURES")
            .await?;
        let open_persistence_reader = world
            .look_up("persistence_assembly:open_persistence_reader")
            .await?;
        let mut rows = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    item(world, &receipt, &text("session_id")).await?,
                    item(world, &receipt, &text("request_id")).await?,
                ]),
            )
            .await?;
            let session_id = part_2;
            let request_id = part_3;
            if session_id.is_none() || request_id.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let scope_4 = world
                .call(
                    &open_persistence_reader,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_owner_recovery:Path",
                        Args::new([item(world, &receipt, &text("db")).await?]),
                    )
                    .await?]),
                )
                .await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let owner = entered_6;
                rows = world
                    .call(
                        &world.get(&owner, "admissions").await?,
                        "match",
                        Args::default()
                            .with("session_id", session_id.clone())
                            .with("request_id", request_id.clone()),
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple({
                    let mut all_8 = Vec::new();
                    all_8.push(world.name("builtins:OSError")?);
                    all_8.push(world.name("builtins:KeyError")?);
                    all_8.push(world.name("builtins:TypeError")?);
                    all_8.push(world.name("builtins:ValueError")?);
                    all_8.extend(world.items(&store_failures).await?);
                    all_8
                }),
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
        Ok(if world.is_true(&rows).await? {
            Val::tuple([
                world
                    .get(&item(world, &rows, &Val::Int(0)).await?, "status")
                    .await?,
                world
                    .get(&item(world, &rows, &Val::Int(0)).await?, "outcome")
                    .await?,
            ])
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_owner_recovery:_has_worker_pid`
fn has_worker_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                            text("SELECT worker_pid FROM tasks WHERE id=?"),
                            Val::tuple([task_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(
            !row.is_none() && (!item(world, &row, &text("worker_pid")).await?.is_none()),
        ))
    })
}

/// `hermes_cli.kanban_owner_recovery:owner_reclaim_paused`
fn owner_reclaim_paused(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let receipt = call(
            world,
            "hermes_cli.kanban_owner_recovery:_owner_receipt",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if receipt.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let row = call(
                world,
                "hermes_cli.kanban_owner_recovery:_admission_row",
                Args::new([receipt.clone()]),
            )
            .await?;
            if !row.is_none()
                && (equal(
                    world,
                    &item(world, &row, &Val::Int(0)).await?,
                    &text("terminal"),
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(
                    equal(
                        world,
                        &item(world, &row, &Val::Int(1)).await?,
                        &text("interrupted"),
                    )
                    .await?,
                )));
            }
            if row.is_none()
                || (contains(
                    world,
                    &set(world, vec![text("queued"), text("unknown")]).await?,
                    &item(world, &row, &Val::Int(0)).await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_owner_recovery:_has_worker_pid",
                        Args::new([conn.clone(), task_id.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            let worker_birth = world
                .look_up("hermes_cli.process_identity:worker_birth")
                .await?;
            return Ok(Flow::Return(Val::Bool(
                !equal(
                    world,
                    &world
                        .call(
                            &worker_birth,
                            "__call__",
                            Args::new([world
                                .call(
                                    &world
                                        .look_up("hermes_cli.kanban_owner_recovery:psutil")
                                        .await?,
                                    "Process",
                                    Args::new([item(world, &receipt, &text("pid")).await?]),
                                )
                                .await?]),
                        )
                        .await?,
                    &item(world, &receipt, &text("birth")).await?,
                )
                .await?,
            )));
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
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.kanban_owner_recovery:psutil")
                                .await?,
                            "Error",
                        )
                        .await?,
                ]),
            )
            .await?
            {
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

/// `hermes_cli.kanban_owner_recovery:_latest_run_event`
fn latest_run_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let kind = locals.take("kind");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT e.payload FROM task_events e JOIN tasks t ON t.current_run_id=e.run_id WHERE t.id=? AND e.task_id=t.id AND e.kind=? ORDER BY e.id DESC LIMIT 1"), Val::tuple([task_id.clone(), kind.clone()])])).await?, "fetchone", Args::default()).await?;
        let mut payload = Val::None;
        let mut done_1 = block(async {
            payload = if world.is_true(&row).await? {
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("payload")).await?]),
                )
                .await?
            } else {
                NewDict::default().done()
            };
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
                    world.name("builtins:TypeError")?,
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
        Ok(
            if world
                .is_instance(&payload, &world.name("builtins:dict")?)
                .await?
            {
                payload.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.kanban_owner_recovery:_host_local_lock`
fn host_local_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock = locals.take("lock");
        let kb = world.look_up("hermes_cli.kanban_db").await?;
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([lock.clone()])).await?;
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &call(world, "builtins:str", Args::new([lock.clone()])).await?,
                        "startswith",
                        Args::new([world.call(&kb, "_host_prefix", Args::default()).await?]),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.kanban_owner_recovery:bound_interpreter_gone`
fn bound_interpreter_gone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let bound = call(
            world,
            "hermes_cli.kanban_owner_recovery:_latest_run_event",
            Args::new([conn.clone(), task_id.clone(), text("worker_bound")]),
        )
        .await?;
        if !world.is_true(&bound).await? {
            return Ok(Val::Bool(false));
        }
        let worker_alive = world
            .look_up("hermes_cli.kanban_db_dispatch:_worker_alive")
            .await?;
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(
                            &worker_alive,
                            "__call__",
                            Args::new([
                                world.call(&bound, "get", Args::new([text("pid")])).await?,
                                world
                                    .call(&bound, "get", Args::new([text("started_at")]))
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.kanban_owner_recovery:_owner_process_gone`
fn owner_process_gone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let mut pid = Val::None;
        let mut done_1 = block(async {
            pid = call(
                world,
                "builtins:int",
                Args::new([item(world, &receipt, &text("pid")).await?]),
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
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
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
        let kb = world.look_up("hermes_cli.kanban_db").await?;
        if !(world
            .is_true(
                &world
                    .call(&kb, "_pid_alive", Args::new([pid.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let mut current = Val::None;
        let mut done_3 = block(async {
            let worker_birth = world
                .look_up("hermes_cli.process_identity:worker_birth")
                .await?;
            current = world
                .call(
                    &worker_birth,
                    "__call__",
                    Args::new([world
                        .call(
                            &world
                                .look_up("hermes_cli.kanban_owner_recovery:psutil")
                                .await?,
                            "Process",
                            Args::new([pid.clone()]),
                        )
                        .await?]),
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
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.kanban_owner_recovery:psutil")
                            .await?,
                        "NoSuchProcess",
                    )
                    .await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            } else if takes(
                world,
                &error_4,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.kanban_owner_recovery:psutil")
                            .await?,
                        "Error",
                    )
                    .await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let birth = world
            .call(&receipt, "get", Args::new([text("birth")]))
            .await?;
        Ok(Val::Bool(
            !birth.is_none() && (!equal(world, &current, &birth).await?),
        ))
    })
}

/// `hermes_cli.kanban_owner_recovery:_run_worker_pids`
fn run_worker_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_row = locals.take("task_row");
        let task_id = locals.take("task_id");
        let recorded = list(vec![Val::tuple([
            item(world, &task_row, &text("worker_pid")).await?,
            item(world, &task_row, &text("worker_started_at")).await?,
        ])]);
        let mut each_1 =
            Each::of(world, &Val::tuple([text("spawned"), text("worker_bound")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let kind = thing_2;
            let payload = call(
                world,
                "hermes_cli.kanban_owner_recovery:_latest_run_event",
                Args::new([conn.clone(), task_id.clone(), kind.clone()]),
            )
            .await?;
            world
                .call(
                    &recorded,
                    "append",
                    Args::new([Val::tuple([
                        world
                            .call(&payload, "get", Args::new([text("pid")]))
                            .await?,
                        world
                            .call(&payload, "get", Args::new([text("started_at")]))
                            .await?,
                    ])]),
                )
                .await?;
        }
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &recorded).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let pid = part_6;
                let fingerprint = part_7;
                if !world.is_true(&pid).await? {
                    continue;
                }
                all_3.push(Val::tuple([
                    call(world, "builtins:int", Args::new([pid.clone()])).await?,
                    fingerprint.clone(),
                ]));
            }
            all_3
        }))
    })
}

/// `hermes_cli.kanban_owner_recovery:owner_attempt_provably_over`
fn owner_attempt_provably_over(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let kb = world.look_up("hermes_cli.kanban_db").await?;
        let worker_alive = world
            .look_up("hermes_cli.kanban_db_dispatch:_worker_alive")
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_owner_recovery:_latest_run_event",
                    Args::new([conn.clone(), task_id.clone(), text("worker_bound")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let receipt = call(
            world,
            "hermes_cli.kanban_owner_recovery:_owner_receipt",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if receipt.is_none() {
            return Ok(Val::Bool(false));
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT claim_lock, claim_expires, worker_pid, worker_started_at, last_heartbeat_at FROM tasks WHERE id=?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_owner_recovery:_host_local_lock",
                        Args::new([item(world, &row, &text("claim_lock")).await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let pids = call(
            world,
            "hermes_cli.kanban_owner_recovery:_run_worker_pids",
            Args::new([conn.clone(), row.clone(), task_id.clone()]),
        )
        .await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &pids).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let pid = part_5;
                let fingerprint = part_6;
                if world
                    .is_true(
                        &world
                            .call(
                                &worker_alive,
                                "__call__",
                                Args::new([pid.clone(), fingerprint.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::Bool(false));
        }
        let admission = call(
            world,
            "hermes_cli.kanban_owner_recovery:_admission_row",
            Args::new([receipt.clone()]),
        )
        .await?;
        let settled = Val::Bool(
            !admission.is_none()
                && (equal(
                    world,
                    &item(world, &admission, &Val::Int(0)).await?,
                    &text("terminal"),
                )
                .await?),
        );
        if world.is_true(&settled).await? && world.is_true(&pids).await? {
            return Ok(Val::Bool(true));
        }
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let expires = world
            .call(
                &kb,
                "_to_epoch",
                Args::new([item(world, &row, &text("claim_expires")).await?]),
            )
            .await?;
        if expires.is_none() || (ordered(world, &expires, &now, std::cmp::Ordering::is_ge).await?) {
            return Ok(Val::Bool(false));
        }
        let heartbeat = world
            .call(
                &kb,
                "_to_epoch",
                Args::new([item(world, &row, &text("last_heartbeat_at")).await?]),
            )
            .await?;
        if !heartbeat.is_none()
            && (ordered(
                world,
                &op(world, Op::Sub, &now, &heartbeat).await?,
                &world
                    .get(&kb, "DEFAULT_CLAIM_HEARTBEAT_MAX_STALE_SECONDS")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_8 = settled.clone();
            if world.is_true(&first_8).await? {
                first_8
            } else {
                {
                    let first_7 = call(world, "builtins:bool", Args::new([pids.clone()])).await?;
                    if world.is_true(&first_7).await? {
                        call(
                            world,
                            "hermes_cli.kanban_owner_recovery:_owner_process_gone",
                            Args::new([receipt.clone()]),
                        )
                        .await?
                    } else {
                        first_7
                    }
                }
            }
        })
    })
}

/// `hermes_cli.kanban_owner_recovery:owner_attempt_note`
fn owner_attempt_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut lost = locals.take("lost");
        if lost.is_none() {
            lost = call(
                world,
                "hermes_cli.kanban_owner_recovery:_latest_run_event",
                Args::new([conn.clone(), task_id.clone(), text("worker_lost")]),
            )
            .await?;
        }
        let reason = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&lost, "get", Args::new([text("reason")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if world.is_true(&reason).await? {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("managed worker lost: ");
                shown_2 += &shown(
                    world,
                    &item(
                        world,
                        &reason,
                        &slice(world, Val::None, Val::Int(80), Val::None).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            });
        }
        let receipt = call(
            world,
            "hermes_cli.kanban_owner_recovery:_owner_receipt",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if receipt.is_none() {
            return Ok(text(""));
        }
        let admission = call(
            world,
            "hermes_cli.kanban_owner_recovery:_admission_row",
            Args::new([receipt.clone()]),
        )
        .await?;
        if !admission.is_none()
            && (equal(
                world,
                &item(world, &admission, &Val::Int(0)).await?,
                &text("terminal"),
            )
            .await?)
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("owner admission settled ");
                shown_3 += &shown(
                    world,
                    &{
                        let first_4 = item(world, &admission, &Val::Int(1)).await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("terminal")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            });
        }
        Ok(text(""))
    })
}

/// `hermes_cli.kanban_owner_recovery:reclaim_error`
fn reclaim_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let claim_lock = locals.take("claim_lock");
        let note = call(
            world,
            "hermes_cli.kanban_owner_recovery:owner_attempt_note",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        op(
            world,
            Op::Add,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("stale_lock=");
                shown_1 += &shown(world, &claim_lock, ' ', "").await?;
                Val::from(shown_1)
            },
            &if world.is_true(&note).await? {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str(" [");
                    shown_2 += &shown(world, &note, ' ', "").await?;
                    shown_2.push_str("]");
                    Val::from(shown_2)
                }
            } else {
                text("")
            },
        )
        .await
    })
}

/// `hermes_cli.kanban_owner_recovery:apply_attempt_note`
fn apply_attempt_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let pid = locals.take("pid");
        let dead = locals.take("dead");
        let lost = call(
            world,
            "hermes_cli.kanban_owner_recovery:_latest_run_event",
            Args::new([conn.clone(), task_id.clone(), text("worker_lost")]),
        )
        .await?;
        let note = call(
            world,
            "hermes_cli.kanban_owner_recovery:owner_attempt_note",
            Args::new([conn.clone(), task_id.clone(), lost.clone()]),
        )
        .await?;
        if !world.is_true(&note).await? {
            return Ok(Val::None);
        }
        let new_1 = note.clone();
        put_item(
            world,
            &world.get(&dead, "event_payload").await?,
            &text("attempt_note"),
            new_1,
        )
        .await?;
        if world.is_true(&lost).await? {
            let new_2 = lost.clone();
            put_item(
                world,
                &world.get(&dead, "event_payload").await?,
                &text("worker_lost"),
                new_2,
            )
            .await?;
            if world
                .is_true(&world.get(&dead, "protocol_violation").await?)
                .await?
            {
                let protocol_violation_error = world
                    .look_up("hermes_cli.kanban_db_dispatch:_PROTOCOL_VIOLATION_ERROR")
                    .await?;
                world
                    .set(&dead, "protocol_violation", Val::Bool(false))
                    .await?;
                world
                    .call(
                        &world.get(&dead, "event_payload").await?,
                        "pop",
                        Args::new([text("protocol_violation"), Val::None]),
                    )
                    .await?;
                let new_3 = world.get(&dead, "kind").await?;
                put_item(
                    world,
                    &world.get(&dead, "event_payload").await?,
                    &text("exit_kind"),
                    new_3,
                )
                .await?;
                world.set(&dead, "event_kind", text("crashed")).await?;
                world
                    .set(
                        &dead,
                        "error_text",
                        op(
                            world,
                            Op::Add,
                            &{
                                let mut shown_4 = String::new();
                                shown_4.push_str("pid ");
                                shown_4 += &shown(world, &pid, ' ', "").await?;
                                shown_4
                                    .push_str(" exited cleanly after its managed worker was lost.");
                                Val::from(shown_4)
                            },
                            &world
                                .call(
                                    &world.get(&dead, "error_text").await?,
                                    "removeprefix",
                                    Args::new([protocol_violation_error.clone()]),
                                )
                                .await?,
                        )
                        .await?,
                    )
                    .await?;
            }
        }
        let worker_output_sep = world
            .look_up("hermes_cli.kanban_db_dispatch:WORKER_OUTPUT_SEP")
            .await?;
        let [part_5, part_6, part_7] = unpack(
            world,
            &world
                .call(
                    &world.get(&dead, "error_text").await?,
                    "partition",
                    Args::new([worker_output_sep.clone()]),
                )
                .await?,
        )
        .await?;
        let head = part_5;
        let sep = part_6;
        let output = part_7;
        world
            .set(&dead, "error_text", {
                let mut shown_8 = String::new();
                shown_8 += &shown(world, &head, ' ', "").await?;
                shown_8.push_str(" [");
                shown_8 += &shown(world, &note, ' ', "").await?;
                shown_8.push_str("]");
                shown_8 += &shown(world, &sep, ' ', "").await?;
                shown_8 += &shown(world, &output, ' ', "").await?;
                Val::from(shown_8)
            })
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_owner_recovery:owner_reclaim_blocked`
fn owner_reclaim_blocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let crash_sweep = locals.take("crash_sweep");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_owner_recovery:owner_reclaim_paused",
                    Args::new([conn.clone(), task_id.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&crash_sweep).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_owner_recovery:bound_interpreter_gone",
                        Args::new([conn.clone(), task_id.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_owner_recovery:owner_attempt_provably_over",
                        Args::new([conn.clone(), task_id.clone()]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.kanban_owner_recovery:owner_reclaim_blocked_after_kill`
fn owner_reclaim_blocked_after_kill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let signalled = locals.take("signalled");
        call(
            world,
            "hermes_cli.kanban_owner_recovery:owner_reclaim_blocked",
            Args::new([conn.clone(), task_id.clone()]).with("crash_sweep", signalled.clone()),
        )
        .await
    })
}

/// `hermes_cli.kanban_owner_recovery:managed_run_exit_code`
fn managed_run_exit_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let task_id = locals.shared("task_id");
        let worker_pid = locals.take("worker_pid");
        let claim_lock = locals.take("claim_lock");
        let latest = world.closure(
            "hermes_cli.kanban_owner_recovery:managed_run_exit_code.<locals>.latest",
            &[],
            managed_run_exit_code_latest,
            vec![Param {
                name: "kind",
                kind: "",
                default: None,
            }],
            &[("conn", &conn), ("task_id", &task_id)],
        );
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&latest, "__call__", Args::new([text("worker_result")]))
                    .await?,
                world
                    .call(&latest, "__call__", Args::new([text("worker_bound")]))
                    .await?,
            ]),
        )
        .await?;
        let result = part_1;
        let bound = part_2;
        let pids = set(world, {
            let mut all_3 = Vec::new();
            all_3.push(worker_pid.clone());
            all_3.extend(
                world
                    .items(&if equal(
                        world,
                        &world
                            .call(&bound, "get", Args::new([text("claim_lock")]))
                            .await?,
                        &claim_lock,
                    )
                    .await?
                    {
                        list(vec![
                            world.call(&bound, "get", Args::new([text("pid")])).await?,
                        ])
                    } else {
                        list(vec![])
                    })
                    .await?,
            );
            all_3
        })
        .await?;
        Ok(
            if (equal(
                world,
                &world
                    .call(&result, "get", Args::new([text("claim_lock")]))
                    .await?,
                &claim_lock,
            )
            .await?)
                && (contains(
                    world,
                    &pids,
                    &world.call(&result, "get", Args::new([text("pid")])).await?,
                )
                .await?)
            {
                world
                    .call(&result, "get", Args::new([text("exit_code")]))
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.kanban_owner_recovery:managed_run_exit_code.<locals>.latest`
fn managed_run_exit_code_latest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let conn = locals.shared("conn");
        let task_id = locals.shared("task_id");
        let row = world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT e.payload FROM task_events e JOIN tasks t ON t.current_run_id=e.run_id WHERE t.id=? AND e.task_id=t.id AND e.kind=? ORDER BY e.id DESC LIMIT 1"), Val::tuple([task_id.get(), kind.clone()])])).await?, "fetchone", Args::default()).await?;
        let mut payload = Val::None;
        let mut done_1 = block(async {
            payload = if world.is_true(&row).await? {
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("payload")).await?]),
                )
                .await?
            } else {
                NewDict::default().done()
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
                .is_instance(&payload, &world.name("builtins:dict")?)
                .await?
            {
                payload.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_owner_recovery:_owner_receipt",
        owner_receipt
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:_admission_row",
        admission_row
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:_has_worker_pid",
        has_worker_pid
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:owner_reclaim_paused",
        owner_reclaim_paused
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:_latest_run_event",
        latest_run_event
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:_host_local_lock",
        host_local_lock
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:bound_interpreter_gone",
        bound_interpreter_gone
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:_owner_process_gone",
        owner_process_gone
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:_run_worker_pids",
        run_worker_pids
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:owner_attempt_provably_over",
        owner_attempt_provably_over
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:owner_attempt_note",
        owner_attempt_note
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:reclaim_error",
        reclaim_error
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:apply_attempt_note",
        apply_attempt_note
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:owner_reclaim_blocked",
        owner_reclaim_blocked
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:owner_reclaim_blocked_after_kill",
        owner_reclaim_blocked_after_kill
    ),
    code!(
        "hermes_cli.kanban_owner_recovery:managed_run_exit_code",
        managed_run_exit_code
    ),
];
