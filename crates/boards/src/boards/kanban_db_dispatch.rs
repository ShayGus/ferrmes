//! `hermes_cli.kanban_db_dispatch` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_dispatch:describe_suppression`
fn describe_suppression(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let results = locals.take("results");
        let counts = NewDict::default().done();
        let mut pressure = Val::None;
        let mut _task_id = Val::None;
        let mut reason = Val::None;
        let mut each_1 = Each::of(world, &results).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let res = thing_2;
            if res.is_none() {
                continue;
            }
            let mut each_3 = Each::of(world, &world.get(&res, "respawn_guarded").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                _task_id = part_5;
                reason = part_6;
                put_item(
                    world,
                    &counts,
                    &reason,
                    op(
                        world,
                        Op::Add,
                        &world
                            .call(&counts, "get", Args::new([reason.clone(), Val::Int(0)]))
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?;
            }
            if world
                .is_true(&world.get(&res, "rate_limited").await?)
                .await?
            {
                put_item(
                    world,
                    &counts,
                    &text("rate_limited"),
                    op(
                        world,
                        Op::Add,
                        &world
                            .call(
                                &counts,
                                "get",
                                Args::new([text("rate_limited"), Val::Int(0)]),
                            )
                            .await?,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&res, "rate_limited").await?]),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
            }
            if world
                .is_true(&world.get(&res, "skipped_locked").await?)
                .await?
            {
                put_item(
                    world,
                    &counts,
                    &text("skipped_locked"),
                    op(
                        world,
                        Op::Add,
                        &world
                            .call(
                                &counts,
                                "get",
                                Args::new([text("skipped_locked"), Val::Int(0)]),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?;
            }
            if world
                .is_true(&world.get(&res, "memory_pressure").await?)
                .await?
            {
                pressure = world.get(&res, "memory_pressure").await?;
            }
        }
        let parts = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.call(&counts, "items", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                let k = part_10;
                let v = part_11;
                all_7.push({
                    let mut shown_12 = String::new();
                    shown_12 += &shown(world, &k, ' ', "").await?;
                    shown_12.push_str("=");
                    shown_12 += &shown(world, &v, ' ', "").await?;
                    Val::from(shown_12)
                });
            }
            all_7
        });
        if world.is_true(&pressure).await? {
            world
                .call(
                    &parts,
                    "append",
                    Args::new([{
                        let mut shown_13 = String::new();
                        shown_13.push_str("memory_pressure=");
                        shown_13 += &shown(world, &pressure, ' ', "").await?;
                        Val::from(shown_13)
                    }]),
                )
                .await?;
        }
        world
            .call(&text(", "), "join", Args::new([parts.clone()]))
            .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_wait_status_from_returncode`
fn wait_status_from_returncode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let returncode = locals.take("returncode");
        op(
            world,
            Op::Left,
            &op(
                world,
                Op::And,
                &call(world, "builtins:int", Args::new([returncode.clone()])).await?,
                &Val::Int(255),
            )
            .await?,
            &Val::Int(8),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_record_worker_exit`
fn record_worker_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let raw_status = locals.take("raw_status");
        if !world.is_true(&pid).await?
            || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::None);
        }
        let now = call(world, "time:time", Args::default()).await?;
        let new_1 = Val::tuple([
            call(world, "builtins:int", Args::new([raw_status.clone()])).await?,
            now.clone(),
        ]);
        put_item(
            world,
            &world
                .look_up("hermes_cli.kanban_db_dispatch:_recent_worker_exits")
                .await?,
            &call(world, "builtins:int", Args::new([pid.clone()])).await?,
            new_1,
        )
        .await?;
        let mut pid_2 = Val::None;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .look_up("hermes_cli.kanban_db_dispatch:_recent_worker_exits")
                    .await?]),
            )
            .await?,
            &op(
                world,
                Op::Floor,
                &world
                    .look_up("hermes_cli.kanban_db_dispatch:_RECENT_WORKER_EXITS_MAX")
                    .await?,
                &Val::Int(2),
            )
            .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let cutoff = op(
                world,
                Op::Sub,
                &now,
                &world
                    .look_up("hermes_cli.kanban_db_dispatch:_RECENT_WORKER_EXIT_TTL_SECONDS")
                    .await?,
            )
            .await?;
            let mut each_2 = Each::of(
                world,
                &list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .look_up("hermes_cli.kanban_db_dispatch:_recent_worker_exits")
                                    .await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let [part_7, part_8] = unpack(world, &thing_6).await?;
                        let p = part_7;
                        let [part_9, part_10] = unpack(world, &part_8).await?;
                        let _s = part_9;
                        let t = part_10;
                        if !(ordered(world, &t, &cutoff, std::cmp::Ordering::is_lt).await?) {
                            continue;
                        }
                        all_4.push(p.clone());
                    }
                    all_4
                }),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                pid_2 = thing_3;
                world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_db_dispatch:_recent_worker_exits")
                            .await?,
                        "pop",
                        Args::new([pid_2.clone(), Val::None]),
                    )
                    .await?;
            }
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .look_up("hermes_cli.kanban_db_dispatch:_recent_worker_exits")
                    .await?]),
            )
            .await?,
            &world
                .look_up("hermes_cli.kanban_db_dispatch:_RECENT_WORKER_EXITS_MAX")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let ordered_ = call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_db_dispatch:_recent_worker_exits")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?])
                .with(
                    "key",
                    world.closure(
                        "hermes_cli.kanban_db_dispatch:_record_worker_exit.<locals>.<lambda>",
                        &[],
                        record_worker_exit_lambda,
                        vec![Param {
                            name: "kv",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                ),
            )
            .await?;
            let mut each_11 = Each::of(
                world,
                &item(
                    world,
                    &ordered_,
                    &slice(
                        world,
                        Val::None,
                        op(
                            world,
                            Op::Floor,
                            &call(world, "builtins:len", Args::new([ordered_.clone()])).await?,
                            &Val::Int(2),
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                pid_2 = part_13;
                let _unused = part_14;
                world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_db_dispatch:_recent_worker_exits")
                            .await?,
                        "pop",
                        Args::new([pid_2.clone(), Val::None]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:_record_worker_exit.<locals>.<lambda>`
fn record_worker_exit_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kv = locals.take("kv");
        Ok(item(world, &item(world, &kv, &Val::Int(1)).await?, &Val::Int(1)).await?)
    })
}

/// `hermes_cli.kanban_db_dispatch:_classify_worker_exit`
fn classify_worker_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let entry = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db_dispatch:_recent_worker_exits")
                    .await?,
                "get",
                Args::new([call(world, "builtins:int", Args::new([pid.clone()])).await?]),
            )
            .await?;
        if entry.is_none() {
            return Ok(Val::tuple([text("unknown"), Val::None]));
        }
        let [part_1, part_2] = unpack(world, &entry).await?;
        let mut raw = part_1;
        let _unused = part_2;
        raw = call(world, "builtins:int", Args::new([raw.clone()])).await?;
        let signal_number = op(world, Op::And, &raw, &Val::Int(127)).await?;
        if equal(world, &signal_number, &Val::Int(0)).await? {
            return call(
                world,
                "hermes_cli.kanban_db_dispatch:_exit_code_kind",
                Args::new([op(
                    world,
                    Op::And,
                    &op(world, Op::Right, &raw, &Val::Int(8)).await?,
                    &Val::Int(255),
                )
                .await?]),
            )
            .await;
        }
        if !equal(world, &signal_number, &Val::Int(127)).await? {
            return Ok(Val::tuple([text("signaled"), signal_number.clone()]));
        }
        Ok(Val::tuple([text("unknown"), Val::None]))
    })
}

/// `hermes_cli.kanban_db_dispatch:_exit_code_kind`
fn exit_code_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        if equal(world, &code_, &Val::Int(0)).await? {
            return Ok(Val::tuple([text("clean_exit"), Val::Int(0)]));
        }
        if equal(
            world,
            &code_,
            &world
                .get(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "KANBAN_RATE_LIMIT_EXIT_CODE",
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::tuple([text("rate_limited"), code_.clone()]));
        }
        if equal(
            world,
            &code_,
            &world
                .get(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "KANBAN_TERMINAL_PROVIDER_EXIT_CODE",
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::tuple([text("terminal_provider"), code_.clone()]));
        }
        Ok(Val::tuple([text("nonzero_exit"), code_.clone()]))
    })
}

/// `hermes_cli.kanban_db_dispatch:_worker_log_exit_code`
fn worker_log_exit_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let board = locals.take("board");
        let mut raw = Val::None;
        let mut done_1 = block(async {
            raw = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "read_worker_log",
                    Args::new([task_id.clone()])
                        .with("tail_bytes", Val::Int(4000))
                        .with("board", board.clone()),
                )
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
        let matches = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db_dispatch:_EXIT_TRAILER_RE")
                    .await?,
                "findall",
                Args::new([{
                    let first_3 = raw.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
        Ok(if world.is_true(&matches).await? {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &matches, &Val::Int(-1)).await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_db_dispatch:reap_worker_zombies`
fn reap_worker_zombies(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reaped = list(vec![]);
        let mut pid = Val::None;
        if world
            .is_true(
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_IS_WINDOWS",
                    )
                    .await?,
            )
            .await?
        {
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world
                                .look_up("hermes_cli.kanban_db_dispatch:_live_worker_procs")
                                .await?,
                            "items",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                pid = part_3;
                let proc = part_4;
                let returncode = world.call(&proc, "poll", Args::default()).await?;
                if returncode.is_none() {
                    continue;
                }
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_record_worker_exit",
                    Args::new([
                        pid.clone(),
                        call(
                            world,
                            "hermes_cli.kanban_db_dispatch:_wait_status_from_returncode",
                            Args::new([returncode.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_db_dispatch:_live_worker_procs")
                            .await?,
                        "pop",
                        Args::new([pid.clone(), Val::None]),
                    )
                    .await?;
                world
                    .call(&reaped, "append", Args::new([pid.clone()]))
                    .await?;
            }
            return Ok(reaped.clone());
        }
        let mut done_5 = block(async {
            let mut status = Val::None;
            loop {
                let mut done_6 = block(async {
                    let [part_7, part_8] = unpack(
                        world,
                        &call(
                            world,
                            "os:waitpid",
                            Args::new([Val::Int(-1), world.look_up("os:WNOHANG").await?]),
                        )
                        .await?,
                    )
                    .await?;
                    pid = part_7;
                    status = part_8;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_9) = &done_6 {
                    let error_9 = error_9.clone();
                    if takes(world, &error_9, &world.name("builtins:ChildProcessError")?).await? {
                        done_6 = block(async {
                            return Ok(Flow::Break);
                        })
                        .await;
                    }
                }
                match done_6? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if equal(world, &pid, &Val::Int(0)).await? {
                    break;
                }
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_record_worker_exit",
                    Args::new([pid.clone(), status.clone()]),
                )
                .await?;
                world
                    .call(&reaped, "append", Args::new([pid.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_5 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                done_5 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(reaped.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_pid_alive`
fn pid_alive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if !world.is_true(&pid).await?
            || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::Bool(false));
        }
        let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &pid_exists,
                        "__call__",
                        Args::new([call(world, "builtins:int", Args::new([pid.clone()])).await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if equal(world, &world.look_up("sys:platform").await?, &text("linux")).await? {
            let mut done_1 = block(async {
                let scope_2 = call(
                    world,
                    "builtins:open",
                    Args::new([
                        {
                            let mut shown_4 = String::new();
                            shown_4.push_str("/proc/");
                            shown_4 += &shown(
                                world,
                                &call(world, "builtins:int", Args::new([pid.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str("/status");
                            Val::from(shown_4)
                        },
                        text("r"),
                    ])
                    .with("encoding", text("utf-8")),
                )
                .await?;
                let entered_5 = enter(world, &scope_2).await?;
                let done_3 = block(async {
                    let f = entered_5;
                    let mut each_6 = Each::of(world, &f).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let line = thing_7;
                        if world
                            .is_true(
                                &world
                                    .call(&line, "startswith", Args::new([text("State:")]))
                                    .await?,
                            )
                            .await?
                        {
                            if contains(
                                world,
                                &item(
                                    world,
                                    &world
                                        .call(&line, "split", Args::new([text(":"), Val::Int(1)]))
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                &text("Z"),
                            )
                            .await?
                            {
                                return Ok(Flow::Return(Val::Bool(false)));
                            }
                            break;
                        }
                    }
                    Ok(Flow::Next)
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
            if let Err(error_8) = &done_1 {
                let error_8 = error_8.clone();
                if takes(
                    world,
                    &error_8,
                    &Val::tuple([
                        world.name("builtins:FileNotFoundError")?,
                        world.name("builtins:PermissionError")?,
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
        } else if equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            let mut done_9 = block(async {
                let proc = call(
                    world,
                    "subprocess:run",
                    Args::new([list(vec![
                        text("ps"),
                        text("-o"),
                        text("stat="),
                        text("-p"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([
                                call(world, "builtins:int", Args::new([pid.clone()])).await?
                            ]),
                        )
                        .await?,
                    ])])
                    .with("stdout", world.look_up("subprocess:PIPE").await?)
                    .with("stderr", world.look_up("subprocess:DEVNULL").await?)
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(1))
                    .with("check", Val::Bool(false)),
                )
                .await?;
                if !equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                if contains(
                    world,
                    &world
                        .call(
                            &{
                                let first_10 = world.get(&proc, "stdout").await?;
                                if world.is_true(&first_10).await? {
                                    first_10
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &text("Z"),
                )
                .await?
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_9 {
                let error_11 = error_11.clone();
                if takes(
                    world,
                    &error_11,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.look_up("subprocess:SubprocessError").await?,
                        world.name("builtins:TimeoutError")?,
                    ]),
                )
                .await?
                {
                    done_9 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_9? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db_dispatch:_process_fingerprint`
fn process_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let current_instantiation_epoch = world
            .look_up("gateway.drain_control:current_instantiation_epoch")
            .await?;
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let start = world
            .call(
                &get_process_start_time,
                "__call__",
                Args::new([call(world, "builtins:int", Args::new([pid.clone()])).await?]),
            )
            .await?;
        if start.is_none() {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&current_instantiation_epoch, "__call__", Args::default())
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("|");
            shown_1 += &shown(world, &start, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban_db_dispatch:_worker_alive`
fn worker_alive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let started_at = locals.take("started_at");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_pid_alive",
                        Args::new([pid.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if equal(
            world,
            &started_at,
            &world
                .look_up("hermes_cli.kanban_db_dispatch:UNVERIFIED_WORKER_FINGERPRINT")
                .await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_pid_recycled",
                        Args::new([pid.clone(), started_at.clone()]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.kanban_db_dispatch:_pid_recycled`
fn pid_recycled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let started_at = locals.take("started_at");
        if started_at.is_none() || !world.is_true(&pid).await? {
            return Ok(Val::Bool(false));
        }
        if equal(
            world,
            &started_at,
            &world
                .look_up("hermes_cli.kanban_db_dispatch:UNVERIFIED_WORKER_FINGERPRINT")
                .await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_instance(&started_at, &world.name("builtins:str")?)
            .await?
            && (contains(world, &started_at, &text("|")).await?)
        {
            return Ok(Val::Bool(
                !equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_process_fingerprint",
                        Args::new([call(world, "builtins:int", Args::new([pid.clone()])).await?]),
                    )
                    .await?,
                    &started_at,
                )
                .await?,
            ));
        }
        let start_times_agree = world.look_up("gateway.status:_start_times_agree").await?;
        let get_process_start_time = world
            .look_up("gateway.status:get_process_start_time")
            .await?;
        let current = world
            .call(
                &get_process_start_time,
                "__call__",
                Args::new([call(world, "builtins:int", Args::new([pid.clone()])).await?]),
            )
            .await?;
        if current.is_none() {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(
                        &world
                            .call(
                                &start_times_agree,
                                "__call__",
                                Args::new([current.clone(), started_at.clone()]),
                            )
                            .await?,
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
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

/// `hermes_cli.kanban_db_dispatch:_kill_fn`
fn kill_fn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let signal_fn = locals.take("signal_fn");
        if !signal_fn.is_none() {
            return Ok(signal_fn.clone());
        }
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.look_up("os").await?, text("kill")]),
                    )
                    .await?,
                )
                .await?
            {
                world.look_up("os:kill").await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.kanban_db_dispatch:_poll_worker_exit`
fn poll_worker_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let started_at = locals.take("started_at");
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(10)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_worker_alive",
                        Args::new([pid.clone(), started_at.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(true));
            }
            call(world, "time:sleep", Args::new([Val::Float(0.5)])).await?;
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.kanban_db_dispatch:_sigkill`
fn sigkill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kill = locals.take("kill");
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            world
                .call(
                    &kill,
                    "__call__",
                    Args::new([
                        call(world, "builtins:int", Args::new([pid.clone()])).await?,
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.look_up("signal").await?,
                                text("SIGKILL"),
                                world.look_up("signal:SIGTERM").await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ProcessLookupError")?,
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

/// `hermes_cli.kanban_db_dispatch:_terminate_reclaimed_worker`
fn terminate_reclaimed_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let claim_lock = locals.take("claim_lock");
        let signal_fn = locals.take("signal_fn");
        let started_at = locals.take("started_at");
        let info = {
            let new_1 = NewDict::default();
            new_1.put(
                text("prev_pid"),
                if world.is_true(&pid).await? {
                    call(world, "builtins:int", Args::new([pid.clone()])).await?
                } else {
                    Val::None
                },
            );
            new_1.put(text("host_local"), Val::Bool(false));
            new_1.put(text("termination_attempted"), Val::Bool(false));
            new_1.put(text("terminated"), Val::Bool(false));
            new_1.put(text("sigkill"), Val::Bool(false));
            new_1.done()
        };
        if !world.is_true(&pid).await?
            || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || !world.is_true(&claim_lock).await?
        {
            return Ok(info.clone());
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([claim_lock.clone()])).await?,
                        "startswith",
                        Args::new([world
                            .call(
                                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                "_host_prefix",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(info.clone());
        }
        put_item(world, &info, &text("host_local"), Val::Bool(true)).await?;
        let kill = call(
            world,
            "hermes_cli.kanban_db_dispatch:_kill_fn",
            Args::new([signal_fn.clone()]),
        )
        .await?;
        if kill.is_none() {
            return Ok(info.clone());
        }
        if equal(
            world,
            &started_at,
            &world
                .look_up("hermes_cli.kanban_db_dispatch:UNVERIFIED_WORKER_FINGERPRINT")
                .await?,
        )
        .await?
        {
            put_item(world, &info, &text("signal_refused"), Val::Bool(true)).await?;
            put_item(
                world,
                &info,
                &text("terminated"),
                Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                    "_pid_alive",
                                    Args::new([pid.clone()]),
                                )
                                .await?,
                        )
                        .await?),
                ),
            )
            .await?;
            return Ok(info.clone());
        }
        if world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_pid_alive",
                        Args::new([pid.clone()]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_pid_recycled",
                        Args::new([pid.clone(), started_at.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            put_item(world, &info, &text("terminated"), Val::Bool(true)).await?;
            put_item(world, &info, &text("pid_recycled"), Val::Bool(true)).await?;
            return Ok(info.clone());
        }
        put_item(
            world,
            &info,
            &text("termination_attempted"),
            Val::Bool(true),
        )
        .await?;
        let mut done_2 = block(async {
            world
                .call(
                    &kill,
                    "__call__",
                    Args::new([
                        call(world, "builtins:int", Args::new([pid.clone()])).await?,
                        world.look_up("signal:SIGTERM").await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                done_2 = block(async {
                    put_item(
                        world,
                        &info,
                        &text("terminated"),
                        Val::Bool(
                            !(world
                                .is_true(
                                    &call(
                                        world,
                                        "hermes_cli.kanban_db_dispatch:_worker_alive",
                                        Args::new([pid.clone(), started_at.clone()]),
                                    )
                                    .await?,
                                )
                                .await?),
                        ),
                    )
                    .await?;
                    return Ok(Flow::Return(info.clone()));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_poll_worker_exit",
                    Args::new([pid.clone(), started_at.clone()]),
                )
                .await?,
            )
            .await?
        {
            put_item(world, &info, &text("terminated"), Val::Bool(true)).await?;
            return Ok(info.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_worker_alive",
                    Args::new([pid.clone(), started_at.clone()]),
                )
                .await?,
            )
            .await?
        {
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_sigkill",
                        Args::new([kill.clone(), pid.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(info.clone());
            }
            put_item(world, &info, &text("sigkill"), Val::Bool(true)).await?;
        }
        put_item(
            world,
            &info,
            &text("terminated"),
            Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db_dispatch:_worker_alive",
                            Args::new([pid.clone(), started_at.clone()]),
                        )
                        .await?,
                    )
                    .await?),
            ),
        )
        .await?;
        Ok(info.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:reap_terminal_workers`
fn reap_terminal_workers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let signal_fn = locals.take("signal_fn");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, task_id, worker_pid, worker_started_at, claim_lock FROM task_runs WHERE ended_at IS NOT NULL AND ended_at <= ? AND worker_pid IS NOT NULL AND worker_started_at IS NOT NULL"), Val::tuple([op(world, Op::Sub, &call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await?, &world.look_up("hermes_cli.kanban_db_dispatch:TERMINAL_WORKER_REAP_GRACE_SECONDS").await?).await?])])).await?, "fetchall", Args::default()).await?;
        let host_prefix = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "_host_prefix",
                Args::default(),
            )
            .await?;
        let reaped = list(vec![]);
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let mut done_3 = block(async {
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_reap_terminal_worker_row",
                    Args::new([
                        conn.clone(),
                        row.clone(),
                        host_prefix.clone(),
                        signal_fn.clone(),
                        reaped.clone(),
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "debug", Args::new([text("kanban dispatch: terminal worker reap failed for run %s (task %s)"), item(world, &row, &text("id")).await?, item(world, &row, &text("task_id")).await?]).with("exc_info", error_4.clone())).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(reaped.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_reap_terminal_worker_row`
fn reap_terminal_worker_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        let host_prefix = locals.take("host_prefix");
        let signal_fn = locals.take("signal_fn");
        let reaped = locals.take("reaped");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("worker_pid")).await?]),
                )
                .await?,
                item(world, &row, &text("worker_started_at")).await?,
            ]),
        )
        .await?;
        let pid = part_1;
        let fingerprint = part_2;
        if (equal(
            world,
            &pid,
            &call(world, "os:getpid", Args::default()).await?,
        )
        .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_3 = item(world, &row, &text("claim_lock")).await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "startswith",
                            Args::new([host_prefix.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if (equal(
            world,
            &fingerprint,
            &world
                .look_up("hermes_cli.kanban_db_dispatch:UNVERIFIED_WORKER_FINGERPRINT")
                .await?,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                            "_pid_alive",
                            Args::new([pid.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let alive = call(
            world,
            "hermes_cli.kanban_db_dispatch:_worker_alive",
            Args::new([pid.clone(), fingerprint.clone()]),
        )
        .await?;
        let mut termination = Val::None;
        if world.is_true(&alive).await? {
            termination = call(
                world,
                "hermes_cli.kanban_db_dispatch:_terminate_reclaimed_worker",
                Args::new([pid.clone(), item(world, &row, &text("claim_lock")).await?])
                    .with("signal_fn", signal_fn.clone())
                    .with("started_at", fingerprint.clone()),
            )
            .await?;
            if !(world
                .is_true(&item(world, &termination, &text("terminated")).await?)
                .await?)
            {
                return Ok(Val::None);
            }
        }
        let scope_4 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
world.call(&conn, "execute", Args::new([text("UPDATE task_runs SET worker_pid = NULL, worker_started_at = NULL WHERE id = ? AND worker_pid = ? AND worker_started_at = ?"), Val::tuple([item(world, &row, &text("id")).await?, pid.clone(), fingerprint.clone()])])).await?;
if world.is_true(&alive).await? {
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), item(world, &row, &text("task_id")).await?, text("terminal_worker_reaped"), { let new_6 = NewDict::default();
new_6.put(text("pid"), pid.clone());
new_6.put(text("worker_started_at"), fingerprint.clone());
new_6.all(&termination, world).await?;
new_6.done() }]).with("run_id", item(world, &row, &text("id")).await?)).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&alive).await? {
            world
                .call(
                    &reaped,
                    "append",
                    Args::new([item(world, &row, &text("task_id")).await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:_worker_survived_termination`
fn worker_survived_termination(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let termination = locals.take("termination");
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_3 = world
                    .call(&termination, "get", Args::new([text("host_local")]))
                    .await?;
                if world.is_true(&first_3).await? {
                    {
                        let first_1 = {
                            let first_2 = world
                                .call(
                                    &termination,
                                    "get",
                                    Args::new([text("termination_attempted")]),
                                )
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                world
                                    .call(&termination, "get", Args::new([text("signal_refused")]))
                                    .await?
                            }
                        };
                        if world.is_true(&first_1).await? {
                            Val::Bool(
                                !(world
                                    .is_true(
                                        &world
                                            .call(
                                                &termination,
                                                "get",
                                                Args::new([text("terminated")]),
                                            )
                                            .await?,
                                    )
                                    .await?),
                            )
                        } else {
                            first_1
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

/// `hermes_cli.kanban_db_dispatch:_defer_reclaim_for_live_worker`
fn defer_reclaim_for_live_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let claim_lock = locals.take("claim_lock");
        let now = locals.take("now");
        let termination = locals.take("termination");
        let reason = locals.take("reason");
        let grace = op(
            world,
            Op::Add,
            &now,
            &world
                .get(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "RECLAIM_DEFER_GRACE_SECONDS",
                )
                .await?,
        )
        .await?;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET claim_expires = ? WHERE id = ? AND status = 'running' AND claim_lock IS ?"), Val::tuple([grace.clone(), task_id.clone(), claim_lock.clone()])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::None));
}
let run_id = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_current_run_id", Args::new([conn.clone(), task_id.clone()])).await?;
if !run_id.is_none() {
world.call(&conn, "execute", Args::new([text("UPDATE task_runs SET claim_expires = ? WHERE id = ?"), Val::tuple([grace.clone(), run_id.clone()])])).await?;
}
let payload = { let new_3 = NewDict::default();
new_3.put(text("reason"), reason.clone());
new_3.put(text("claim_lock"), claim_lock.clone());
new_3.put(text("claim_expires_now"), grace.clone());
new_3.done() };
world.call(&payload, "update", Args::new([termination.clone()])).await?;
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), task_id.clone(), text("reclaim_deferred"), payload.clone()]).with("run_id", run_id.clone())).await?;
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

/// `hermes_cli.kanban_db_dispatch:heartbeat_worker`
fn heartbeat_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let note = locals.take("note");
        let expected_run_id = locals.take("expected_run_id");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut sql =
                text("UPDATE tasks SET last_heartbeat_at = ? WHERE id = ? AND status = 'running'");
            let mut params = Val::tuple([now.clone(), task_id.clone()]);
            if !expected_run_id.is_none() {
                sql = change(world, Op::Add, &sql, &text(" AND current_run_id = ?")).await?;
                params = change(
                    world,
                    Op::Add,
                    &params,
                    &Val::tuple([call(
                        world,
                        "builtins:int",
                        Args::new([expected_run_id.clone()]),
                    )
                    .await?]),
                )
                .await?;
            }
            let cur = world
                .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                .await?;
            if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let run_id = if !expected_run_id.is_none() {
                call(world, "builtins:int", Args::new([expected_run_id.clone()])).await?
            } else {
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_current_run_id",
                        Args::new([conn.clone(), task_id.clone()]),
                    )
                    .await?
            };
            if !run_id.is_none() {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE task_runs SET last_heartbeat_at = ? WHERE id = ?"),
                            Val::tuple([now.clone(), run_id.clone()]),
                        ]),
                    )
                    .await?;
            }
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "_append_event",
                    Args::new([
                        conn.clone(),
                        task_id.clone(),
                        text("heartbeat"),
                        if world.is_true(&note).await? {
                            {
                                let new_3 = NewDict::default();
                                new_3.put(text("note"), note.clone());
                                new_3.done()
                            }
                        } else {
                            Val::None
                        },
                    ])
                    .with("run_id", run_id.clone()),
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
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db_dispatch:enforce_max_runtime`
fn enforce_max_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let signal_fn = locals.take("signal_fn");
        let timed_out = list(vec![]);
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let host_prefix = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "_host_prefix",
                Args::default(),
            )
            .await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT t.id, t.worker_pid, t.worker_started_at,        COALESCE(r.started_at, t.started_at) AS active_started_at,        t.max_runtime_seconds, t.claim_lock FROM tasks t LEFT JOIN task_runs r ON r.id = t.current_run_id WHERE t.status = 'running' AND t.max_runtime_seconds IS NOT NULL   AND COALESCE(r.started_at, t.started_at) IS NOT NULL   AND t.worker_pid IS NOT NULL")])).await?, "fetchall", Args::default()).await?;
        let owner_reclaim_blocked = world
            .look_up("hermes_cli.kanban_owner_recovery:owner_reclaim_blocked")
            .await?;
        let owner_reclaim_blocked_after_kill = world
            .look_up("hermes_cli.kanban_owner_recovery:owner_reclaim_blocked_after_kill")
            .await?;
        let mut retry_status = Val::None;
        let mut cur = Val::None;
        let mut payload = Val::None;
        let mut run_id = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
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
            let lock = {
                let first_3 = item(world, &row, &text("claim_lock")).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("")
                }
            };
            if !(world
                .is_true(
                    &world
                        .call(&lock, "startswith", Args::new([host_prefix.clone()]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let elapsed = op(world, Op::Sub, &now, &{
                let first_4 = world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_to_epoch",
                        Args::new([item(world, &row, &text("active_started_at")).await?]),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    now.clone()
                }
            })
            .await?;
            let limit = call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("max_runtime_seconds")).await?]),
            )
            .await?;
            if ordered(world, &elapsed, &limit, std::cmp::Ordering::is_lt).await? {
                continue;
            }
            let pid = call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("worker_pid")).await?]),
            )
            .await?;
            let tid = item(world, &row, &text("id")).await?;
            let started_at = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "_row_get",
                    Args::new([row.clone(), text("worker_started_at")]),
                )
                .await?;
            if (equal(
                world,
                &started_at,
                &world
                    .look_up("hermes_cli.kanban_db_dispatch:UNVERIFIED_WORKER_FINGERPRINT")
                    .await?,
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                "_pid_alive",
                                Args::new([pid.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "warning", Args::new([text("kanban: task %s worker pid %s exceeded max runtime but has no verified identity; not signalled"), tid.clone(), pid.clone()])).await?;
                continue;
            }
            let mut killed = Val::Bool(false);
            let kill = call(
                world,
                "hermes_cli.kanban_db_dispatch:_kill_fn",
                Args::new([signal_fn.clone()]),
            )
            .await?;
            if !kill.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                "_pid_alive",
                                Args::new([pid.clone()]),
                            )
                            .await?,
                    )
                    .await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.kanban_db_dispatch:_pid_recycled",
                                Args::new([pid.clone(), started_at.clone()]),
                            )
                            .await?,
                        )
                        .await?)
            {
                let scope_5 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([
                        world.name("builtins:ProcessLookupError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?;
                enter(world, &scope_5).await?;
                let done_6 = block(async {
                    world
                        .call(
                            &kill,
                            "__call__",
                            Args::new([pid.clone(), world.look_up("signal:SIGTERM").await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_5, done_6).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_poll_worker_exit",
                    Args::new([pid.clone(), started_at.clone()]),
                )
                .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db_dispatch:_worker_alive",
                            Args::new([pid.clone(), started_at.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    killed = call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_sigkill",
                        Args::new([kill.clone(), pid.clone()]),
                    )
                    .await?;
                }
            }
            let error = {
                let mut shown_7 = String::new();
                shown_7.push_str("elapsed ");
                shown_7 += &shown(
                    world,
                    &call(world, "builtins:int", Args::new([elapsed.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str("s > limit ");
                shown_7 += &shown(world, &limit, ' ', "").await?;
                shown_7.push_str("s");
                Val::from(shown_7)
            };
            let scope_8 = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "write_txn",
                    Args::new([conn.clone()]),
                )
                .await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
if world.is_true(&world.call(&owner_reclaim_blocked_after_kill, "__call__", Args::new([conn.clone(), tid.clone()]).with("signalled", Val::Bool(true))).await?).await? {
return Ok(Flow::Continue);
}
retry_status = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_retry_status_for_run", Args::new([conn.clone(), tid.clone()])).await?;
cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ?, claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL, last_heartbeat_at = NULL WHERE id = ? AND status = 'running'   AND worker_pid = ? AND claim_lock IS ?"), Val::tuple([retry_status.clone(), tid.clone(), pid.clone(), item(world, &row, &text("claim_lock")).await?])])).await?;
if equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
payload = { let new_10 = NewDict::default();
new_10.put(text("pid"), pid.clone());
new_10.put(text("elapsed_seconds"), call(world, "builtins:int", Args::new([elapsed.clone()])).await?);
new_10.put(text("limit_seconds"), limit.clone());
new_10.put(text("sigkill"), killed.clone());
new_10.put(text("retry_status"), retry_status.clone());
new_10.done() };
run_id = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_end_run", Args::new([conn.clone(), tid.clone()]).with("outcome", text("timed_out")).with("status", text("timed_out")).with("error", error.clone()).with("metadata", payload.clone())).await?;
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), tid.clone(), text("timed_out"), payload.clone()]).with("run_id", run_id.clone())).await?;
world.call(&timed_out, "append", Args::new([tid.clone()])).await?;
}
Ok(Flow::Next)
}).await;
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_record_task_failure",
                    Args::new([conn.clone(), tid.clone()])
                        .with("error", error.clone())
                        .with("outcome", text("timed_out"))
                        .with("release_claim", Val::Bool(false))
                        .with("end_run", Val::Bool(false))
                        .with("event_payload_extra", {
                            let new_11 = NewDict::default();
                            new_11.put(text("pid"), pid.clone());
                            new_11.put(text("sigkill"), killed.clone());
                            new_11.put(text("retry_status"), retry_status.clone());
                            new_11.done()
                        }),
                )
                .await?;
            }
        }
        Ok(timed_out.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:detect_stale_running`
fn detect_stale_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let stale_timeout_seconds = locals.take("stale_timeout_seconds");
        let signal_fn = locals.take("signal_fn");
        if ordered(
            world,
            &stale_timeout_seconds,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let reclaimed = list(vec![]);
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT t.id, t.worker_pid, t.worker_started_at, t.last_heartbeat_at, t.claim_lock,        COALESCE(r.started_at, t.started_at) AS active_started_at FROM tasks t LEFT JOIN task_runs r ON r.id = t.current_run_id WHERE t.status = 'running'")])).await?, "fetchall", Args::default()).await?;
        let owner_reclaim_blocked = world
            .look_up("hermes_cli.kanban_owner_recovery:owner_reclaim_blocked")
            .await?;
        let owner_reclaim_blocked_after_kill = world
            .look_up("hermes_cli.kanban_owner_recovery:owner_reclaim_blocked_after_kill")
            .await?;
        let mut retry_status = Val::None;
        let mut cur = Val::None;
        let mut payload = Val::None;
        let mut run_id = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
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
            if item(world, &row, &text("active_started_at"))
                .await?
                .is_none()
            {
                continue;
            }
            let elapsed = op(world, Op::Sub, &now, &{
                let first_3 = world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_to_epoch",
                        Args::new([item(world, &row, &text("active_started_at")).await?]),
                    )
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    now.clone()
                }
            })
            .await?;
            if ordered(
                world,
                &elapsed,
                &stale_timeout_seconds,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                continue;
            }
            let last_hb = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "_to_epoch",
                    Args::new([item(world, &row, &text("last_heartbeat_at")).await?]),
                )
                .await?;
            let hb_age = if !last_hb.is_none() {
                op(world, Op::Sub, &now, &last_hb).await?
            } else {
                Val::None
            };
            if !hb_age.is_none()
                && (ordered(
                    world,
                    &hb_age,
                    &world
                        .look_up("hermes_cli.kanban_db_dispatch:_STALE_HEARTBEAT_GAP_SECONDS")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                continue;
            }
            let pid = item(world, &row, &text("worker_pid")).await?;
            let tid = item(world, &row, &text("id")).await?;
            let lock = {
                let first_4 = item(world, &row, &text("claim_lock")).await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("")
                }
            };
            let termination = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "_terminate_reclaimed_worker",
                    Args::new([pid.clone(), lock.clone()])
                        .with("signal_fn", signal_fn.clone())
                        .with(
                            "started_at",
                            world
                                .call(
                                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                    "_row_get",
                                    Args::new([row.clone(), text("worker_started_at")]),
                                )
                                .await?,
                        ),
                )
                .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_worker_survived_termination",
                        Args::new([termination.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_defer_reclaim_for_live_worker",
                    Args::new([
                        conn.clone(),
                        tid.clone(),
                        lock.clone(),
                        now.clone(),
                        termination.clone(),
                    ])
                    .with("reason", text("heartbeat_stale_worker_alive")),
                )
                .await?;
                continue;
            }
            let scope_5 = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "write_txn",
                    Args::new([conn.clone()]),
                )
                .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
if world.is_true(&world.call(&owner_reclaim_blocked_after_kill, "__call__", Args::new([conn.clone(), tid.clone()]).with("signalled", call(world, "builtins:bool", Args::new([world.call(&termination, "get", Args::new([text("termination_attempted")])).await?])).await?)).await?).await? {
return Ok(Flow::Continue);
}
retry_status = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_retry_status_for_run", Args::new([conn.clone(), tid.clone()])).await?;
cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ?, claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL, last_heartbeat_at = NULL WHERE id = ? AND status = 'running'   AND claim_lock IS ?"), Val::tuple([retry_status.clone(), tid.clone(), item(world, &row, &text("claim_lock")).await?])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Continue);
}
payload = { let new_7 = NewDict::default();
new_7.put(text("elapsed_seconds"), call(world, "builtins:int", Args::new([elapsed.clone()])).await?);
new_7.put(text("last_heartbeat_at"), world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_opt_int", Args::new([last_hb.clone()])).await?);
new_7.put(text("heartbeat_age_seconds"), world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_opt_int", Args::new([hb_age.clone()])).await?);
new_7.put(text("timeout_seconds"), stale_timeout_seconds.clone());
new_7.put(text("pid"), if world.is_true(&pid).await? { call(world, "builtins:int", Args::new([pid.clone()])).await? } else { Val::None });
new_7.put(text("retry_status"), retry_status.clone());
new_7.done() };
world.call(&payload, "update", Args::new([termination.clone()])).await?;
run_id = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_end_run", Args::new([conn.clone(), tid.clone()]).with("outcome", text("stale")).with("status", text("stale")).with("error", op(world, Op::Add, &if !hb_age.is_none() { { let mut shown_8 = String::new();
shown_8.push_str("no heartbeat for ");
shown_8 += &shown(world, &call(world, "builtins:int", Args::new([hb_age.clone()])).await?, ' ', "").await?;
shown_8.push_str("s ");
Val::from(shown_8) } } else { text("no heartbeat ever") }, &{ let mut shown_9 = String::new();
shown_9.push_str(" after ");
shown_9 += &shown(world, &call(world, "builtins:int", Args::new([elapsed.clone()])).await?, ' ', "").await?;
shown_9.push_str("s running");
Val::from(shown_9) }).await?).with("metadata", payload.clone())).await?;
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), tid.clone(), text("stale"), payload.clone()]).with("run_id", run_id.clone())).await?;
world.call(&reclaimed, "append", Args::new([tid.clone()])).await?;
Ok(Flow::Next)
}).await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(reclaimed.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:reconcile_orphaned_running`
fn reconcile_orphaned_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let reconciled = list(vec![]);
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, claim_lock, claim_expires, worker_pid, worker_started_at FROM tasks WHERE status = 'running'   AND (claim_lock IS NULL OR claim_expires IS NULL)")])).await?, "fetchall", Args::default()).await?;
        let owner_reclaim_blocked = world
            .look_up("hermes_cli.kanban_owner_recovery:owner_reclaim_blocked")
            .await?;
        let mut cur = Val::None;
        let mut payload = Val::None;
        let mut run_id = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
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
            let tid = item(world, &row, &text("id")).await?;
            let pid = item(world, &row, &text("worker_pid")).await?;
            if world.is_true(&pid).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_db_dispatch:_worker_alive",
                            Args::new([
                                pid.clone(),
                                world
                                    .call(
                                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                        "_row_get",
                                        Args::new([row.clone(), text("worker_started_at")]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
            {
                world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "debug", Args::new([text("kanban reconcile: task %s has broken claim bookkeeping but pid %s is alive on this host — deferring"), tid.clone(), pid.clone()])).await?;
                continue;
            }
            let scope_3 = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "write_txn",
                    Args::new([conn.clone()]),
                )
                .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
if world.is_true(&world.call(&owner_reclaim_blocked, "__call__", Args::new([conn.clone(), tid.clone()])).await?).await? {
return Ok(Flow::Continue);
}
cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = 'ready', claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL, last_heartbeat_at = NULL WHERE id = ? AND status = 'running'   AND claim_lock IS ? AND claim_expires IS ?"), Val::tuple([tid.clone(), item(world, &row, &text("claim_lock")).await?, item(world, &row, &text("claim_expires")).await?])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Continue);
}
payload = { let new_5 = NewDict::default();
new_5.put(text("reason"), text("orphaned_running"));
new_5.put(text("claim_lock"), item(world, &row, &text("claim_lock")).await?);
new_5.put(text("claim_expires"), world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_to_epoch", Args::new([item(world, &row, &text("claim_expires")).await?])).await?);
new_5.put(text("worker_pid"), if world.is_true(&pid).await? { call(world, "builtins:int", Args::new([pid.clone()])).await? } else { Val::None });
new_5.put(text("now"), now.clone());
new_5.done() };
run_id = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_end_run", Args::new([conn.clone(), tid.clone()]).with("outcome", text("reclaimed")).with("status", text("reclaimed")).with("error", text("orphaned running card (broken claim bookkeeping)")).with("metadata", payload.clone())).await?;
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_insert_comment", Args::new([conn.clone(), tid.clone(), text("dispatcher"), text("reconciliation: card was 'running' with no valid claim (dead/gone worker) — requeued to ready"), now.clone()])).await?;
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), tid.clone(), text("reconciled"), payload.clone()]).with("run_id", run_id.clone())).await?;
world.call(&reconciled, "append", Args::new([tid.clone()])).await?;
Ok(Flow::Next)
}).await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "info", Args::new([text("kanban reconcile: requeued orphaned running task %s (claim_lock=%r, worker_pid=%r)"), tid.clone(), item(world, &row, &text("claim_lock")).await?, pid.clone()])).await?;
        }
        Ok(reconciled.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_error_fingerprint`
fn error_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error_text = locals.take("error_text");
        let mut fp = call(
            world,
            "re:sub",
            Args::new([
                text("\\bpid \\d+\\b"),
                text("pid N"),
                item(
                    world,
                    &error_text,
                    &slice(world, Val::None, Val::Int(80), Val::None).await?,
                )
                .await?,
            ]),
        )
        .await?;
        fp = call(
            world,
            "re:sub",
            Args::new([text("\\b\\d{10,}\\b"), text("<TS>"), fp.clone()]),
        )
        .await?;
        world
            .call(
                &world.call(&fp, "lower", Args::default()).await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_protocol_violation_streak`
fn protocol_violation_streak(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut streak = Val::Int(0);
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT outcome, error, metadata FROM task_runs WHERE task_id = ? AND ended_at IS NOT NULL ORDER BY id DESC LIMIT ?"), Val::tuple([task_id.clone(), world.look_up("hermes_cli.kanban_db_dispatch:_PROTOCOL_VIOLATION_SCAN_LIMIT").await?])])).await?, "fetchall", Args::default()).await?;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let outcome = {
                let first_3 = item(world, &row, &text("outcome")).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("")
                }
            };
            if equal(world, &outcome, &text("rate_limited")).await? {
                continue;
            }
            let head = item(
                world,
                &world
                    .call(
                        &{
                            let first_4 = item(world, &row, &text("error")).await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        },
                        "partition",
                        Args::new([world
                            .look_up("hermes_cli.kanban_db_dispatch:WORKER_OUTPUT_SEP")
                            .await?]),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            if (equal(world, &outcome, &text("crashed")).await?)
                && (world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(
                                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                        "_json_dict",
                                        Args::new([item(world, &row, &text("metadata")).await?]),
                                    )
                                    .await?,
                                "get",
                                Args::new([text("protocol_violation")]),
                            )
                            .await?,
                    )
                    .await?
                    || (contains(world, &head, &text("protocol violation")).await?))
            {
                streak = change(world, Op::Add, &streak, &Val::Int(1)).await?;
                continue;
            }
            break;
        }
        Ok(streak.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_exit_summary_marker`
fn exit_summary_marker(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = world.look_up("agent.i18n:t").await?;
        world
            .call(
                &t,
                "__call__",
                Args::new([text("cli.session.exit_resume_hint")]),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_log_noise_prefixes`
fn log_noise_prefixes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = world.look_up("agent.i18n:t").await?;
        Ok(Val::tuple([
            text("session_id:"),
            text("Query:"),
            world
                .call(
                    &t,
                    "__call__",
                    Args::new([text("cli.chat.initializing_agent")]),
                )
                .await?,
        ]))
    })
}

/// `hermes_cli.kanban_db_dispatch:_worker_final_output`
fn worker_final_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let board = locals.take("board");
        let mut raw = Val::None;
        let mut done_1 = block(async {
            raw = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "read_worker_log",
                    Args::new([task_id.clone()])
                        .with("tail_bytes", Val::Int(4000))
                        .with("board", board.clone()),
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&raw).await? {
            return Ok(text(""));
        }
        raw = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_db_dispatch:_EXIT_TRAILER_RE")
                    .await?,
                "sub",
                Args::new([text(""), raw.clone()]),
            )
            .await?;
        let cut = world
            .call(
                &raw,
                "rfind",
                Args::new([call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_exit_summary_marker",
                    Args::default(),
                )
                .await?]),
            )
            .await?;
        if !equal(world, &cut, &Val::Int(-1)).await? {
            raw = item(
                world,
                &raw,
                &slice(world, Val::None, cut.clone(), Val::None).await?,
            )
            .await?;
        }
        let lines = list(vec![]);
        let mut each_3 = Each::of(
            world,
            &world.call(&raw, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let mut ln = thing_4;
            ln = world
                .call(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.kanban_db_dispatch:_LOG_CHROME")
                                .await?,
                            "sub",
                            Args::new([text(""), ln.clone()]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&ln).await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &ln,
                                "startswith",
                                Args::new([call(
                                    world,
                                    "hermes_cli.kanban_db_dispatch:_log_noise_prefixes",
                                    Args::default(),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(&lines, "append", Args::new([ln.clone()]))
                    .await?;
            }
        }
        item(
            world,
            &world
                .call(&text(" "), "join", Args::new([lines.clone()]))
                .await?,
            &slice(world, Val::Int(-400), Val::None, Val::None).await?,
        )
        .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_DeadWorker.run_outcome`
fn dead_worker_run_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if world
                .is_true(&world.get(&this, "rate_limited").await?)
                .await?
            {
                text("rate_limited")
            } else {
                text("crashed")
            },
        )
    })
}

/// `hermes_cli.kanban_db_dispatch:_classify_dead_worker`
fn classify_dead_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let claimer = locals.take("claimer");
        let exit_code = locals.take("exit_code");
        let task_id = locals.take("task_id");
        let board = locals.take("board");
        let dead = call(
            world,
            "hermes_cli.kanban_db_dispatch:_classify_dead_worker_exit",
            Args::new([pid.clone(), claimer.clone(), exit_code.clone()])
                .with("task_id", task_id.clone())
                .with("board", board.clone()),
        )
        .await?;
        if world.is_true(&task_id).await?
            && !(world
                .is_true(&world.get(&dead, "rate_limited").await?)
                .await?)
        {
            let worker_output = call(
                world,
                "hermes_cli.kanban_db_dispatch:_worker_final_output",
                Args::new([task_id.clone()]).with("board", board.clone()),
            )
            .await?;
            if world.is_true(&worker_output).await? {
                let own_1 = dead.clone();
                let new = change(world, Op::Add, &world.get(&own_1, "error_text").await?, &{
                    let mut shown_2 = String::new();
                    shown_2 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.kanban_db_dispatch:WORKER_OUTPUT_SEP")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2 += &shown(world, &worker_output, 'r', "").await?;
                    Val::from(shown_2)
                })
                .await?;
                world.set(&own_1, "error_text", new).await?;
                let new_3 = worker_output.clone();
                put_item(
                    world,
                    &world.get(&dead, "event_payload").await?,
                    &text("worker_output"),
                    new_3,
                )
                .await?;
            }
        }
        Ok(dead.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_classify_dead_worker_exit`
fn classify_dead_worker_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let claimer = locals.take("claimer");
        let exit_code = locals.take("exit_code");
        let task_id = locals.take("task_id");
        let board = locals.take("board");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_dispatch:_classify_worker_exit",
                Args::new([pid.clone()]),
            )
            .await?,
        )
        .await?;
        let mut kind = part_1;
        let mut code_ = part_2;
        if !exit_code.is_none() {
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_exit_code_kind",
                    Args::new([call(world, "builtins:int", Args::new([exit_code.clone()])).await?]),
                )
                .await?,
            )
            .await?;
            kind = part_3;
            code_ = part_4;
        } else if (equal(world, &kind, &text("unknown")).await?) && world.is_true(&task_id).await? {
            let logged = call(
                world,
                "hermes_cli.kanban_db_dispatch:_worker_log_exit_code",
                Args::new([task_id.clone()]).with("board", board.clone()),
            )
            .await?;
            if !logged.is_none() {
                let [part_5, part_6] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_exit_code_kind",
                        Args::new([logged.clone()]),
                    )
                    .await?,
                )
                .await?;
                kind = part_5;
                code_ = part_6;
            }
        }
        if equal(world, &kind, &text("clean_exit")).await? {
            return call(
                world,
                "hermes_cli.kanban_db_dispatch:_DeadWorker",
                Args::new([
                    kind.clone(),
                    code_.clone(),
                    world
                        .look_up("hermes_cli.kanban_db_dispatch:_PROTOCOL_VIOLATION_ERROR")
                        .await?,
                    text("protocol_violation"),
                    {
                        let new_7 = NewDict::default();
                        new_7.put(text("pid"), pid.clone());
                        new_7.put(text("claimer"), claimer.clone());
                        new_7.put(text("exit_code"), code_.clone());
                        new_7.put(text("protocol_violation"), Val::Bool(true));
                        new_7.done()
                    },
                ])
                .with("protocol_violation", Val::Bool(true)),
            )
            .await;
        }
        if equal(world, &kind, &text("rate_limited")).await? {
            return call(world, "hermes_cli.kanban_db_dispatch:_DeadWorker", Args::new([kind.clone(), code_.clone(), { let mut shown_8 = String::new();
shown_8.push_str("pid ");
shown_8 += &shown(world, &pid, ' ', "").await?;
shown_8.push_str(" exited rate-limited (quota wall) — requeued without counting a failure");
Val::from(shown_8) }, text("rate_limited"), { let new_9 = NewDict::default();
new_9.put(text("pid"), pid.clone());
new_9.put(text("claimer"), claimer.clone());
new_9.put(text("exit_code"), code_.clone());
new_9.done() }]).with("rate_limited", Val::Bool(true))).await;
        }
        if equal(world, &kind, &text("terminal_provider")).await? {
            return call(world, "hermes_cli.kanban_db_dispatch:_DeadWorker", Args::new([kind.clone(), code_.clone(), { let mut shown_10 = String::new();
shown_10.push_str("pid ");
shown_10 += &shown(world, &pid, ' ', "").await?;
shown_10.push_str(" exited on a terminal provider error (exit ");
shown_10 += &shown(world, &code_, ' ', "").await?;
shown_10.push_str("): the provider rejected this profile's credential or model — fix the configuration, then unblock.");
Val::from(shown_10) }, text("crashed"), { let new_11 = NewDict::default();
new_11.put(text("pid"), pid.clone());
new_11.put(text("claimer"), claimer.clone());
new_11.put(text("exit_kind"), kind.clone());
new_11.put(text("exit_code"), code_.clone());
new_11.put(text("terminal_provider"), Val::Bool(true));
new_11.done() }]).with("terminal_provider", Val::Bool(true))).await;
        }
        let mut error_text = Val::None;
        if equal(world, &kind, &text("nonzero_exit")).await? {
            error_text = {
                let mut shown_12 = String::new();
                shown_12.push_str("pid ");
                shown_12 += &shown(world, &pid, ' ', "").await?;
                shown_12.push_str(" exited with code ");
                shown_12 += &shown(world, &code_, ' ', "").await?;
                Val::from(shown_12)
            };
        } else if equal(world, &kind, &text("signaled")).await? {
            error_text = {
                let mut shown_13 = String::new();
                shown_13.push_str("pid ");
                shown_13 += &shown(world, &pid, ' ', "").await?;
                shown_13.push_str(" killed by signal ");
                shown_13 += &shown(world, &code_, ' ', "").await?;
                Val::from(shown_13)
            };
        } else {
            error_text = {
                let mut shown_14 = String::new();
                shown_14.push_str("pid ");
                shown_14 += &shown(world, &pid, ' ', "").await?;
                shown_14.push_str(" not alive");
                Val::from(shown_14)
            };
        }
        let event_payload = {
            let new_15 = NewDict::default();
            new_15.put(text("pid"), pid.clone());
            new_15.put(text("claimer"), claimer.clone());
            new_15.done()
        };
        if !code_.is_none() && (!equal(world, &kind, &text("unknown")).await?) {
            put_item(world, &event_payload, &text("exit_kind"), kind.clone()).await?;
            put_item(world, &event_payload, &text("exit_code"), code_.clone()).await?;
        }
        call(
            world,
            "hermes_cli.kanban_db_dispatch:_DeadWorker",
            Args::new([
                kind.clone(),
                code_.clone(),
                error_text.clone(),
                text("crashed"),
                event_payload.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_reclaim_dead_workers`
fn reclaim_dead_workers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let board = locals.take("board");
        let sweep = call(
            world,
            "hermes_cli.kanban_db_dispatch:_CrashSweep",
            Args::default(),
        )
        .await?;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, worker_pid, worker_started_at, claim_lock, started_at, assignee FROM tasks WHERE status = 'running' AND worker_pid IS NOT NULL")])).await?, "fetchall", Args::default()).await?;
let host_prefix = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_host_prefix", Args::default()).await?;
let apply_attempt_note = world.look_up("hermes_cli.kanban_owner_recovery:apply_attempt_note").await?;
let managed_run_exit_code = world.look_up("hermes_cli.kanban_owner_recovery:managed_run_exit_code").await?;
let owner_reclaim_blocked = world.look_up("hermes_cli.kanban_owner_recovery:owner_reclaim_blocked").await?;
let mut each_3 = Each::of(world, &rows).await?;
while let Some(thing_4) = each_3.next(world).await? {
let row = thing_4;
let lock = { let first_5 = item(world, &row, &text("claim_lock")).await?;
if world.is_true(&first_5).await? { first_5 } else { text("") } };
if !(world.is_true(&world.call(&lock, "startswith", Args::new([host_prefix.clone()])).await?).await?) {
continue;
}
let started_at = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_to_epoch", Args::new([world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_row_get", Args::new([row.clone(), text("started_at")])).await?])).await?;
if !started_at.is_none() && (ordered(world, &op(world, Op::Sub, &call(world, "time:time", Args::default()).await?, &started_at).await?, &world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_resolve_crash_grace_seconds", Args::default()).await?, std::cmp::Ordering::is_lt).await?) {
continue;
}
if world.is_true(&call(world, "hermes_cli.kanban_db_dispatch:_worker_alive", Args::new([item(world, &row, &text("worker_pid")).await?, world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_row_get", Args::new([row.clone(), text("worker_started_at")])).await?])).await?).await? {
continue;
}
if world.is_true(&world.call(&owner_reclaim_blocked, "__call__", Args::new([conn.clone(), item(world, &row, &text("id")).await?]).with("crash_sweep", Val::Bool(true))).await?).await? {
continue;
}
let pid = call(world, "builtins:int", Args::new([item(world, &row, &text("worker_pid")).await?])).await?;
let exit_code = world.call(&managed_run_exit_code, "__call__", Args::new([conn.clone(), item(world, &row, &text("id")).await?, pid.clone(), item(world, &row, &text("claim_lock")).await?])).await?;
let dead = call(world, "hermes_cli.kanban_db_dispatch:_classify_dead_worker", Args::new([pid.clone(), item(world, &row, &text("claim_lock")).await?, exit_code.clone()]).with("task_id", item(world, &row, &text("id")).await?).with("board", board.clone())).await?;
world.call(&apply_attempt_note, "__call__", Args::new([conn.clone(), item(world, &row, &text("id")).await?, pid.clone(), dead.clone()])).await?;
let retry_status = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_retry_status_for_run", Args::new([conn.clone(), item(world, &row, &text("id")).await?])).await?;
let new_6 = retry_status.clone();
put_item(world, &world.get(&dead, "event_payload").await?, &text("retry_status"), new_6).await?;
let cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ?, claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL WHERE id = ? AND status = 'running'   AND worker_pid = ? AND claim_lock IS ?"), Val::tuple([retry_status.clone(), item(world, &row, &text("id")).await?, pid.clone(), item(world, &row, &text("claim_lock")).await?])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
continue;
}
let run_id = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_end_run", Args::new([conn.clone(), item(world, &row, &text("id")).await?]).with("outcome", world.get(&dead, "run_outcome").await?).with("status", world.get(&dead, "run_outcome").await?).with("error", world.get(&dead, "error_text").await?).with("metadata", call(world, "builtins:dict", Args::new([world.get(&dead, "event_payload").await?])).await?)).await?;
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), item(world, &row, &text("id")).await?, world.get(&dead, "event_kind").await?, world.get(&dead, "event_payload").await?]).with("run_id", run_id.clone())).await?;
world.call(&world.get(&sweep, "exited_hook_payloads").await?, "append", Args::new([{ let new_7 = NewDict::default();
new_7.put(text("task_id"), item(world, &row, &text("id")).await?);
new_7.put(text("assignee"), item(world, &row, &text("assignee")).await?);
new_7.put(text("run_id"), run_id.clone());
new_7.put(text("worker_pid"), pid.clone());
new_7.put(text("exit_kind"), world.get(&dead, "kind").await?);
new_7.put(text("exit_code"), world.get(&dead, "code").await?);
new_7.put(text("outcome"), world.get(&dead, "run_outcome").await?);
new_7.put(text("retry_status"), retry_status.clone());
new_7.done() }])).await?;
if world.is_true(&world.get(&dead, "rate_limited").await?).await? || world.is_true(&world.get(&dead, "protocol_violation").await?).await? {
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET last_failure_error = ? WHERE id = ?"), Val::tuple([item(world, &world.get(&dead, "error_text").await?, &slice(world, Val::None, Val::Int(500), Val::None).await?).await?, item(world, &row, &text("id")).await?])])).await?;
}
if world.is_true(&world.get(&dead, "rate_limited").await?).await? {
world.call(&world.get(&sweep, "rate_limited").await?, "append", Args::new([item(world, &row, &text("id")).await?])).await?;
}
else {
world.call(&world.get(&sweep, "crashed").await?, "append", Args::new([item(world, &row, &text("id")).await?])).await?;
world.call(&world.get(&sweep, "crash_details").await?, "append", Args::new([Val::tuple([item(world, &row, &text("id")).await?, pid.clone(), item(world, &row, &text("claim_lock")).await?, dead.clone()])])).await?;
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(sweep.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_account_crashes`
fn account_crashes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let crash_details = locals.take("crash_details");
        let auto_blocked = list(vec![]);
        let fp_counts = NewDict::default().done();
        let mut dead = Val::None;
        let mut each_1 = Each::of(world, &crash_details).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let mut _unused = part_3;
            _unused = part_4;
            _unused = part_5;
            dead = part_6;
            let fp = call(
                world,
                "hermes_cli.kanban_db_dispatch:_error_fingerprint",
                Args::new([world.get(&dead, "error_text").await?]),
            )
            .await?;
            put_item(
                world,
                &fp_counts,
                &fp,
                op(
                    world,
                    Op::Add,
                    &world
                        .call(&fp_counts, "get", Args::new([fp.clone(), Val::Int(0)]))
                        .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?;
        }
        let mut streak = Val::None;
        let mut trow = Val::None;
        let mut task_override = Val::None;
        let mut violation_limit = Val::None;
        let mut tripped = Val::None;
        let mut is_systemic = Val::None;
        let mut extra = Val::None;
        let mut each_7 = Each::of(world, &crash_details).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10, part_11, part_12] = unpack(world, &thing_8).await?;
            let tid = part_9;
            let pid = part_10;
            let claimer = part_11;
            dead = part_12;
            let error_text = world.get(&dead, "error_text").await?;
            if world
                .is_true(&world.get(&dead, "protocol_violation").await?)
                .await?
            {
                streak = call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_protocol_violation_streak",
                    Args::new([conn.clone(), tid.clone()]),
                )
                .await?;
                trow = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT max_retries FROM tasks WHERE id = ?"),
                                    Val::tuple([tid.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                if trow.is_none() {
                    continue;
                }
                task_override = world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_row_get",
                        Args::new([trow.clone(), text("max_retries")]),
                    )
                    .await?;
                violation_limit = if !task_override.is_none() {
                    call(world, "builtins:int", Args::new([task_override.clone()])).await?
                } else {
                    world
                        .look_up("hermes_cli.kanban_db_dispatch:_PROTOCOL_VIOLATION_FAILURE_LIMIT")
                        .await?
                };
                if ordered(world, &streak, &violation_limit, std::cmp::Ordering::is_lt).await? {
                    continue;
                }
                tripped = call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_record_task_failure",
                    Args::new([conn.clone(), tid.clone()])
                        .with("error", error_text.clone())
                        .with("outcome", text("crashed"))
                        .with("failure_limit", violation_limit.clone())
                        .with("force_trip", Val::Bool(true))
                        .with("release_claim", Val::Bool(false))
                        .with("end_run", Val::Bool(false))
                        .with("event_payload_extra", {
                            let new_13 = NewDict::default();
                            new_13.put(text("pid"), pid.clone());
                            new_13.put(text("claimer"), claimer.clone());
                            new_13.put(text("protocol_violations"), streak.clone());
                            new_13.put(text("protocol_violation_limit"), violation_limit.clone());
                            new_13.done()
                        }),
                )
                .await?;
            } else if world
                .is_true(&world.get(&dead, "terminal_provider").await?)
                .await?
            {
                tripped = call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_record_task_failure",
                    Args::new([conn.clone(), tid.clone()])
                        .with("error", error_text.clone())
                        .with("outcome", text("crashed"))
                        .with("force_trip", Val::Bool(true))
                        .with("release_claim", Val::Bool(false))
                        .with("end_run", Val::Bool(false))
                        .with("event_payload_extra", {
                            let new_14 = NewDict::default();
                            new_14.put(text("pid"), pid.clone());
                            new_14.put(text("claimer"), claimer.clone());
                            new_14.put(text("terminal_provider"), Val::Bool(true));
                            new_14.done()
                        }),
                )
                .await?;
            } else {
                is_systemic = Val::Bool(
                    ordered(
                        world,
                        &world
                            .call(
                                &fp_counts,
                                "get",
                                Args::new([
                                    call(
                                        world,
                                        "hermes_cli.kanban_db_dispatch:_error_fingerprint",
                                        Args::new([error_text.clone()]),
                                    )
                                    .await?,
                                    Val::Int(0),
                                ]),
                            )
                            .await?,
                        &Val::Int(3),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?,
                );
                extra = {
                    let new_15 = NewDict::default();
                    new_15.put(text("pid"), pid.clone());
                    new_15.put(text("claimer"), claimer.clone());
                    new_15.done()
                };
                if world.is_true(&is_systemic).await? {
                    put_item(world, &extra, &text("sticky"), Val::Bool(true)).await?;
                }
                tripped = call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_record_task_failure",
                    Args::new([conn.clone(), tid.clone()])
                        .with("error", error_text.clone())
                        .with("outcome", text("crashed"))
                        .with(
                            "failure_limit",
                            if world.is_true(&is_systemic).await? {
                                Val::Int(1)
                            } else {
                                Val::None
                            },
                        )
                        .with("release_claim", Val::Bool(false))
                        .with("end_run", Val::Bool(false))
                        .with("event_payload_extra", extra.clone()),
                )
                .await?;
            }
            if world.is_true(&tripped).await? {
                world
                    .call(&auto_blocked, "append", Args::new([tid.clone()]))
                    .await?;
            }
        }
        Ok(auto_blocked.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:detect_crashed_workers`
fn detect_crashed_workers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let board = locals.take("board");
        let sweep = call(
            world,
            "hermes_cli.kanban_db_dispatch:_reclaim_dead_workers",
            Args::new([conn.clone()]).with("board", board.clone()),
        )
        .await?;
        let auto_blocked = if world
            .is_true(&world.get(&sweep, "crash_details").await?)
            .await?
        {
            call(
                world,
                "hermes_cli.kanban_db_dispatch:_account_crashes",
                Args::new([conn.clone(), world.get(&sweep, "crash_details").await?]),
            )
            .await?
        } else {
            list(vec![])
        };
        let new_1 = auto_blocked.clone();
        world
            .set(
                &world
                    .look_up("hermes_cli.kanban_db_dispatch:detect_crashed_workers")
                    .await?,
                "_last_auto_blocked",
                new_1,
            )
            .await?;
        let new_2 = world.get(&sweep, "rate_limited").await?;
        world
            .set(
                &world
                    .look_up("hermes_cli.kanban_db_dispatch:detect_crashed_workers")
                    .await?,
                "_last_rate_limited",
                new_2,
            )
            .await?;
        if world
            .is_true(&world.get(&sweep, "exited_hook_payloads").await?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                            "_kanban_observer_consumed",
                            Args::new([text("on_kanban_worker_exited")]),
                        )
                        .await?,
                )
                .await?
        {
            let board_2 = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "get_current_board",
                    Args::default(),
                )
                .await?;
            let mut each_3 =
                Each::of(world, &world.get(&sweep, "exited_hook_payloads").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let mut hook_fields = thing_4;
                hook_fields =
                    call(world, "builtins:dict", Args::new([hook_fields.clone()])).await?;
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_fire_kanban_lifecycle_hook",
                        Args::new([
                            text("on_kanban_worker_exited"),
                            world
                                .call(&hook_fields, "pop", Args::new([text("task_id")]))
                                .await?,
                        ])
                        .with("board", board_2.clone())
                        .all_named(&hook_fields, world)
                        .await?,
                    )
                    .await?;
            }
        }
        world.get(&sweep, "crashed").await
    })
}

/// `hermes_cli.kanban_db_dispatch:_record_task_failure`
fn record_task_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let mut error = locals.take("error");
        let outcome = locals.take("outcome");
        let mut failure_limit = locals.take("failure_limit");
        let force_trip = locals.take("force_trip");
        let release_claim = locals.take("release_claim");
        let end_run = locals.take("end_run");
        let event_payload_extra = locals.take("event_payload_extra");
        let infrastructure = locals.take("infrastructure");
        if failure_limit.is_none() {
            failure_limit = world
                .look_up("hermes_cli.kanban_db_dispatch:DEFAULT_FAILURE_LIMIT")
                .await?;
        }
        error = item(
            world,
            &error,
            &slice(world, Val::None, Val::Int(500), Val::None).await?,
        )
        .await?;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT consecutive_failures, status, max_retries, current_run_id FROM tasks WHERE id = ?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if row.is_none() {
return Ok(Flow::Return(Val::Bool(false)));
}
let retry_status = if world.is_true(&release_claim).await? { world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_retry_status_for_run", Args::new([conn.clone(), task_id.clone(), item(world, &row, &text("current_run_id")).await?])).await? } else { if equal(world, &item(world, &row, &text("status")).await?, &text("review")).await? { text("review") } else { text("ready") } };
let failures = op(world, Op::Add, &call(world, "builtins:int", Args::new([item(world, &row, &text("consecutive_failures")).await?])).await?, &if world.is_true(&infrastructure).await? { Val::Int(0) } else { Val::Int(1) }).await?;
let task_override = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_row_get", Args::new([row.clone(), text("max_retries")])).await?;
let mut effective_limit = Val::None;
let mut limit_source = Val::None;
if !task_override.is_none() {
let [part_3, part_4] = unpack(world, &Val::tuple([call(world, "builtins:int", Args::new([task_override.clone()])).await?, text("task")])).await?;
effective_limit = part_3;
limit_source = part_4;
}
else {
let [part_5, part_6] = unpack(world, &Val::tuple([call(world, "builtins:int", Args::new([failure_limit.clone()])).await?, text("dispatcher")])).await?;
effective_limit = part_5;
limit_source = part_6;
}
let mut run_id = Val::None;
if world.is_true(&infrastructure).await? || !(world.is_true(&force_trip).await? || (ordered(world, &failures, &effective_limit, std::cmp::Ordering::is_ge).await?)) {
if world.is_true(&release_claim).await? {
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET status = ?, claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL, consecutive_failures = ?, last_failure_error = ? WHERE id = ? AND status = 'running'"), Val::tuple([retry_status.clone(), failures.clone(), error.clone(), task_id.clone()])])).await?;
}
else {
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET consecutive_failures = ?, last_failure_error = ? WHERE id = ?"), Val::tuple([failures.clone(), error.clone(), task_id.clone()])])).await?;
}
if world.is_true(&end_run).await? {
let detail = { let new_7 = NewDict::default();
new_7.put(text("failures"), failures.clone());
new_7.put(text("retry_status"), retry_status.clone());
new_7.done() };
if world.is_true(&infrastructure).await? {
put_item(world, &detail, &text("infrastructure"), Val::Bool(true)).await?;
}
run_id = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_end_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", outcome.clone()).with("status", outcome.clone()).with("error", error.clone()).with("metadata", detail.clone())).await?;
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), task_id.clone(), outcome.clone(), { let new_8 = NewDict::default();
new_8.put(text("error"), error.clone());
new_8.all(&detail, world).await?;
new_8.done() }]).with("run_id", run_id.clone())).await?;
}
return Ok(Flow::Return(Val::Bool(false)));
}
world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("UPDATE tasks SET status = 'blocked', "), &if world.is_true(&release_claim).await? { text("claim_lock = NULL, claim_expires = NULL, worker_pid = NULL, worker_started_at = NULL, ") } else { text("") }).await?, &text("consecutive_failures = ?, last_failure_error = ? WHERE id = ? AND status IN ('running', 'ready', 'review')")).await?, Val::tuple([failures.clone(), error.clone(), task_id.clone()])])).await?;
let payload = { let new_9 = NewDict::default();
new_9.put(text("failures"), failures.clone());
new_9.put(text("effective_limit"), effective_limit.clone());
new_9.put(text("limit_source"), limit_source.clone());
new_9.put(text("error"), error.clone());
new_9.put(text("trigger_outcome"), outcome.clone());
new_9.put(text("retry_status"), retry_status.clone());
new_9.done() };
run_id = Val::None;
if world.is_true(&end_run).await? {
run_id = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_end_run", Args::new([conn.clone(), task_id.clone()]).with("outcome", text("gave_up")).with("status", text("gave_up")).with("error", error.clone()).with("metadata", { let new_10 = NewDict::default();
new_10.put(text("failures"), failures.clone());
new_10.put(text("trigger_outcome"), outcome.clone());
new_10.put(text("effective_limit"), effective_limit.clone());
new_10.put(text("limit_source"), limit_source.clone());
new_10.put(text("retry_status"), retry_status.clone());
new_10.done() })).await?;
}
if world.is_true(&force_trip).await? {
put_item(world, &payload, &text("sticky"), Val::Bool(true)).await?;
}
if world.is_true(&event_payload_extra).await? {
world.call(&payload, "update", Args::new([event_payload_extra.clone()])).await?;
}
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), task_id.clone(), text("gave_up"), payload.clone()]).with("run_id", run_id.clone())).await?;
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

/// `hermes_cli.kanban_db_dispatch:_set_worker_pid`
fn set_worker_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let pid = locals.take("pid");
        let mut run_id = locals.take("run_id");
        let claim_lock = locals.take("claim_lock");
        let started_at = {
            let first_1 = call(
                world,
                "hermes_cli.kanban_db_dispatch:_process_fingerprint",
                Args::new([call(world, "builtins:int", Args::new([pid.clone()])).await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .look_up("hermes_cli.kanban_db_dispatch:UNVERIFIED_WORKER_FINGERPRINT")
                    .await?
            }
        };
        let scope_2 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
if run_id.is_none() {
run_id = world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_current_run_id", Args::new([conn.clone(), task_id.clone()])).await?;
}
let cur = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET worker_pid = ?, worker_started_at = ? WHERE id = ? AND status = 'running' AND current_run_id IS ? AND worker_pid IS NULL AND (? IS NULL OR claim_lock = ?)"), Val::tuple([call(world, "builtins:int", Args::new([pid.clone()])).await?, started_at.clone(), task_id.clone(), run_id.clone(), claim_lock.clone(), claim_lock.clone()])])).await?;
if world.is_true(&world.get(&cur, "rowcount").await?).await? {
world.call(&conn, "execute", Args::new([text("UPDATE task_runs SET worker_pid = ?, worker_started_at = ? WHERE id = ?"), Val::tuple([call(world, "builtins:int", Args::new([pid.clone()])).await?, started_at.clone(), run_id.clone()])])).await?;
}
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), task_id.clone(), text("spawned"), { let new_4 = NewDict::default();
new_4.put(text("pid"), call(world, "builtins:int", Args::new([pid.clone()])).await?);
new_4.put(text("started_at"), started_at.clone());
new_4.done() }]).with("run_id", run_id.clone())).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:adopt_worker_pid`
fn adopt_worker_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let run_id = locals.shared("run_id");
        let pid = locals.take("pid");
        let claim_lock = locals.shared("claim_lock");
        let sel =
            text("SELECT status, current_run_id, worker_pid, claim_lock FROM tasks WHERE id = ?");
        let live = world.closure(
            "hermes_cli.kanban_db_dispatch:adopt_worker_pid.<locals>._live",
            &[],
            adopt_worker_pid_live,
            vec![Param {
                name: "r",
                kind: "",
                default: None,
            }],
            &[("claim_lock", &claim_lock), ("run_id", &run_id)],
        );
        let mut row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([sel.clone(), Val::tuple([task_id.clone()])]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&live, "__call__", Args::new([row.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let host = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "_host_prefix",
                Args::default(),
            )
            .await?;
        if (!item(world, &row, &text("worker_pid")).await?.is_none())
            || !(world
                .is_true(
                    &world
                        .call(
                            &{
                                let first_1 = item(world, &row, &text("claim_lock")).await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            },
                            "startswith",
                            Args::new([host.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(true));
        }
        let started_at = {
            let first_2 = call(
                world,
                "hermes_cli.kanban_db_dispatch:_process_fingerprint",
                Args::new([call(world, "builtins:int", Args::new([pid.clone()])).await?]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .look_up("hermes_cli.kanban_db_dispatch:UNVERIFIED_WORKER_FINGERPRINT")
                    .await?
            }
        };
        let scope_3 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
row = world.call(&world.call(&conn, "execute", Args::new([sel.clone(), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if !(world.is_true(&world.call(&live, "__call__", Args::new([row.clone()])).await?).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
if (item(world, &row, &text("worker_pid")).await?.is_none()) && world.is_true(&world.call(&{ let first_6 = item(world, &row, &text("claim_lock")).await?;
if world.is_true(&first_6).await? { first_6 } else { text("") } }, "startswith", Args::new([host.clone()])).await?).await? {
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET worker_pid = ?, worker_started_at = ? WHERE id = ?"), Val::tuple([call(world, "builtins:int", Args::new([pid.clone()])).await?, started_at.clone(), task_id.clone()])])).await?;
world.call(&conn, "execute", Args::new([text("UPDATE task_runs SET worker_pid = ?, worker_started_at = ? WHERE id = ?"), Val::tuple([call(world, "builtins:int", Args::new([pid.clone()])).await?, started_at.clone(), call(world, "builtins:int", Args::new([run_id.get()])).await?])])).await?;
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), task_id.clone(), text("worker_registered"), { let new_5 = NewDict::default();
new_5.put(text("pid"), call(world, "builtins:int", Args::new([pid.clone()])).await?);
new_5.put(text("started_at"), started_at.clone());
new_5.done() }]).with("run_id", call(world, "builtins:int", Args::new([run_id.get()])).await?)).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db_dispatch:adopt_worker_pid.<locals>._live`
fn adopt_worker_pid_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        let claim_lock = locals.shared("claim_lock");
        let run_id = locals.shared("run_id");
        Ok({
            let first_3 = Val::Bool(!r.is_none());
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(
                        equal(
                            world,
                            &item(world, &r, &text("status")).await?,
                            &text("running"),
                        )
                        .await?,
                    );
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(
                                equal(
                                    world,
                                    &item(world, &r, &text("current_run_id")).await?,
                                    &call(world, "builtins:int", Args::new([run_id.get()])).await?,
                                )
                                .await?,
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    claim_lock.get().is_none()
                                        || (equal(
                                            world,
                                            &item(world, &r, &text("claim_lock")).await?,
                                            &claim_lock.get(),
                                        )
                                        .await?),
                                )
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
        })
    })
}

/// `hermes_cli.kanban_db_dispatch:_clear_failure_counter`
fn clear_failure_counter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET consecutive_failures = 0, last_failure_error = NULL WHERE id = ?"), Val::tuple([task_id.clone()])])).await?;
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

/// `hermes_cli.kanban_db_dispatch:_profile_exists_fn`
fn profile_exists_fn(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalize_profile_name = Shared::of(Val::None);
        let profile_exists = Shared::of(Val::None);
        let mut done_1 = block(async {
            normalize_profile_name.set(
                world
                    .look_up("hermes_cli.profiles:normalize_profile_name")
                    .await?,
            );
            profile_exists.set(
                world
                    .look_up("hermes_cli.profiles_run_elsewhere:profile_exists_here")
                    .await?,
            );
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    if call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_dispatch_profile_allowlist",
                        Args::new([world.name("builtins:str")?]),
                    )
                    .await?
                    .is_none()
                    {
                        return Ok(Flow::Return(Val::None));
                    }
                    world
                        .call(
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                    "_log",
                                )
                                .await?,
                            "warning",
                            Args::new([text(
                                "kanban: hermes_cli.profiles unimportable — claiming no cards",
                            )])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(world.closure(
                        "hermes_cli.kanban_db_dispatch:_profile_exists_fn.<locals>.<lambda>",
                        &[],
                        profile_exists_fn_lambda,
                        vec![Param {
                            name: "_name",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    )));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let allowlist = Shared::of(
            call(
                world,
                "hermes_cli.kanban_db_dispatch:_dispatch_profile_allowlist",
                Args::new([normalize_profile_name.get()]),
            )
            .await?,
        );
        if allowlist.get().is_none() {
            return Ok(profile_exists.get());
        }
        let gated = world.closure(
            "hermes_cli.kanban_db_dispatch:_profile_exists_fn.<locals>._gated",
            &[],
            profile_exists_fn_gated,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[
                ("allowlist", &allowlist),
                ("normalize_profile_name", &normalize_profile_name),
                ("profile_exists", &profile_exists),
            ],
        );
        Ok(gated.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_profile_exists_fn.<locals>.<lambda>`
fn profile_exists_fn_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `hermes_cli.kanban_db_dispatch:_profile_exists_fn.<locals>._gated`
fn profile_exists_fn_gated(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let allowlist = locals.shared("allowlist");
        let normalize_profile_name = locals.shared("normalize_profile_name");
        let profile_exists = locals.shared("profile_exists");
        let mut canon = Val::None;
        let mut done_1 = block(async {
            canon = world
                .call(
                    &normalize_profile_name.get(),
                    "__call__",
                    Args::new([name.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok({
            let first_3 = Val::Bool(contains(world, &allowlist.get(), &canon).await?);
            if world.is_true(&first_3).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&profile_exists.get(), "__call__", Args::new([name.clone()]))
                        .await?]),
                )
                .await?
            } else {
                first_3
            }
        })
    })
}

/// `hermes_cli.kanban_db_dispatch:_dispatch_profile_allowlist`
fn dispatch_profile_allowlist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalize_profile_name = locals.take("normalize_profile_name");
        let mut kanban = Val::None;
        let mut done_1 = block(async {
            let load_user_config_effective = world
                .look_up("hermes_cli.config_effective:load_user_config_effective")
                .await?;
            kanban = world
                .call(
                    &{
                        let first_2 = world
                            .call(
                                &load_user_config_effective,
                                "__call__",
                                Args::default().with("fail_closed", Val::Bool(true)),
                            )
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("kanban")]),
                )
                .await?;
            if !kanban.is_none()
                && !(world
                    .is_instance(
                        &kanban,
                        &world
                            .look_up("hermes_cli.kanban_db_dispatch:Mapping")
                            .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("the `kanban` section is ");
                            shown_3 += &shown(
                                world,
                                &world
                                    .get(
                                        &call(world, "builtins:type", Args::new([kanban.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_3.push_str(", not a mapping");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "warning", Args::new([text("kanban: kanban.dispatch_profiles cannot be resolved (%s: %s) — this home claims no cards"), world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?, exc.clone()])).await?;
return Ok(Flow::Return(call(world, "builtins:frozenset", Args::default()).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&kanban, &world.name("builtins:dict")?)
            .await?)
            || (!contains(world, &kanban, &text("dispatch_profiles")).await?)
        {
            return Ok(Val::None);
        }
        let raw = item(world, &kanban, &text("dispatch_profiles")).await?;
        if raw.is_none()
            || (world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
                && !(world
                    .is_true(&world.call(&raw, "strip", Args::default()).await?)
                    .await?))
        {
            world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "warning", Args::new([text("kanban: kanban.dispatch_profiles is present but empty — this home claims no cards; omit the key to allow any existing profile")])).await?;
            return call(world, "builtins:frozenset", Args::default()).await;
        }
        let names = if world
            .is_instance(
                &raw,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &raw).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let n_2 = thing_7;
                    all_5.push(call(world, "builtins:str", Args::new([n_2.clone()])).await?);
                }
                all_5
            })
        } else {
            world
                .call(
                    &call(world, "builtins:str", Args::new([raw.clone()])).await?,
                    "split",
                    Args::new([text(",")]),
                )
                .await?
        };
        let allowed = call(world, "builtins:set", Args::default()).await?;
        let mut each_8 = Each::of(world, &names).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let n = thing_9;
            let mut done_10 = block(async {
                world
                    .call(
                        &allowed,
                        "add",
                        Args::new([world
                            .call(&normalize_profile_name, "__call__", Args::new([n.clone()]))
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:ValueError")?).await? {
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
        call(world, "builtins:frozenset", Args::new([allowed.clone()])).await
    })
}

/// `hermes_cli.kanban_db_dispatch:dispatch_profile_allowlist_summary`
fn dispatch_profile_allowlist_summary(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut normalize_profile_name = Val::None;
        let mut done_1 = block(async {
            normalize_profile_name = world
                .look_up("hermes_cli.profiles:normalize_profile_name")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_dispatch_profile_allowlist",
                        Args::new([world.name("builtins:str")?]),
                    )
                    .await?
                    .is_none()
                    {
                        return Ok(Flow::Return(text("any")));
                    }
                    return Ok(Flow::Return({
                        let mut shown_3 = String::new();
                        shown_3.push_str("none (fail-closed: profiles unavailable: ");
                        shown_3 += &shown(world, &exc, ' ', "").await?;
                        shown_3.push_str(")");
                        Val::from(shown_3)
                    }));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let allowlist = call(
            world,
            "hermes_cli.kanban_db_dispatch:_dispatch_profile_allowlist",
            Args::new([normalize_profile_name.clone()]),
        )
        .await?;
        if allowlist.is_none() {
            return Ok(text("any"));
        }
        if world.is_true(&allowlist).await? {
            return world
                .call(
                    &text(", "),
                    "join",
                    Args::new([
                        call(world, "builtins:sorted", Args::new([allowlist.clone()])).await?,
                    ]),
                )
                .await;
        }
        Ok(text(
            "none (fail-closed: kanban.dispatch_profiles is present but names no valid profile, or the config could not be read — omit the key to allow any)",
        ))
    })
}

/// `hermes_cli.kanban_db_dispatch:_has_spawnable`
fn has_spawnable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let status = locals.take("status");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT DISTINCT assignee FROM tasks WHERE status = ? AND assignee IS NOT NULL AND claim_lock IS NULL"), Val::tuple([status.clone()])])).await?, "fetchall", Args::default()).await?;
        if !world.is_true(&rows).await? {
            return Ok(Val::Bool(false));
        }
        let profile_exists = call(
            world,
            "hermes_cli.kanban_db_dispatch:_profile_exists_fn",
            Args::default(),
        )
        .await?;
        if profile_exists.is_none() {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &rows).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let row = thing_4;
                if world
                    .is_true(
                        &world
                            .call(
                                &profile_exists,
                                "__call__",
                                Args::new([item(world, &row, &text("assignee")).await?]),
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
        }))
    })
}

/// `hermes_cli.kanban_db_dispatch:has_spawnable_ready`
fn has_spawnable_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "hermes_cli.kanban_db_dispatch:_has_spawnable",
            Args::new([conn.clone(), text("ready")]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_dispatch:has_spawnable_review`
fn has_spawnable_review(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "hermes_cli.kanban_db_dispatch:_has_spawnable",
            Args::new([conn.clone(), text("review")]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_dispatch:review_dispatch_enabled`
fn review_dispatch_enabled(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &{
                                        let first_2 = world
                                            .call(&load_config, "__call__", Args::default())
                                            .await?;
                                        if world.is_true(&first_2).await? {
                                            first_2
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    "get",
                                    Args::new([text("kanban"), NewDict::default().done()]),
                                )
                                .await?,
                            "get",
                            Args::new([text("review_dispatch"), Val::Bool(true)]),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.kanban_db_dispatch:_system_memory_sample`
fn system_memory_sample(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let sample_memory = world
                .look_up("gateway.lifecycle_ledger:sample_memory")
                .await?;
            return Ok(Flow::Return({
                let first_2 = world
                    .call(&sample_memory, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:derive_default_max_in_progress`
fn derive_default_max_in_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut sample = locals.take("sample");
        if sample.is_none() {
            sample = call(
                world,
                "hermes_cli.kanban_db_dispatch:_system_memory_sample",
                Args::default(),
            )
            .await?;
        }
        let total_kib = world
            .call(&sample, "get", Args::new([text("mem_total_kib")]))
            .await?;
        if world
            .is_instance(&total_kib, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(&total_kib, &world.name("builtins:int")?)
                .await?)
            || (ordered(world, &total_kib, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::None);
        }
        let workers = op(
            world,
            Op::Floor,
            &op(world, Op::Floor, &total_kib, &Val::Int(1024)).await?,
            &world
                .look_up("hermes_cli.kanban_db_dispatch:MEMORY_GUARD_MB_PER_WORKER")
                .await?,
        )
        .await?;
        call(
            world,
            "builtins:max",
            Args::new([
                world
                    .look_up("hermes_cli.kanban_db_dispatch:DERIVED_MAX_IN_PROGRESS_FLOOR")
                    .await?,
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        workers.clone(),
                        world
                            .look_up(
                                "hermes_cli.kanban_db_dispatch:DERIVED_MAX_IN_PROGRESS_CEILING",
                            )
                            .await?,
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_dispatch:resolve_max_in_progress`
fn resolve_max_in_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configured = locals.take("configured");
        if !configured.is_none() {
            return Ok(configured.clone());
        }
        call(
            world,
            "hermes_cli.kanban_db_dispatch:derive_default_max_in_progress",
            Args::default(),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_kanban_config`
fn kanban_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut section = Val::None;
        let mut done_1 = block(async {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            section = world
                .call(
                    &{
                        let first_2 = world
                            .call(&load_config_readonly, "__call__", Args::default())
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("kanban")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
                .is_instance(&section, &world.name("builtins:dict")?)
                .await?
            {
                section.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.kanban_db_dispatch:resolve_dispatch_caps`
fn resolve_dispatch_caps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut max_spawn = locals.take("max_spawn");
        let cfg = call(
            world,
            "hermes_cli.kanban_db_dispatch:_kanban_config",
            Args::default(),
        )
        .await?;
        let mut raw_spawn = Val::None;
        if max_spawn.is_none()
            && (is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([{
                        raw_spawn = world
                            .call(&cfg, "get", Args::new([text("max_spawn")]))
                            .await?;
                        raw_spawn.clone()
                    }]),
                )
                .await?,
                &world.name("builtins:int")?,
            ))
        {
            max_spawn = raw_spawn.clone();
        }
        let mut a = Val::None;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("max_spawn"), max_spawn.clone());
            new_1.put(
                text("max_in_progress"),
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:resolve_max_in_progress",
                    Args::new([{
                        let first_2 = call(
                            world,
                            "hermes_cli.kanban_db_dispatch:_positive_int",
                            Args::new([
                                world
                                    .call(&cfg, "get", Args::new([text("max_in_progress")]))
                                    .await?,
                                Val::Int(0),
                            ]),
                        )
                        .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::None
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(text("max_in_progress_per_profile"), {
                let first_3 = call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_positive_int",
                    Args::new([
                        world
                            .call(
                                &cfg,
                                "get",
                                Args::new([text("max_in_progress_per_profile")]),
                            )
                            .await?,
                        Val::Int(0),
                    ]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::None
                }
            });
            new_1.put(
                text("default_assignee"),
                if world
                    .is_instance(
                        &{
                            a = world
                                .call(&cfg, "get", Args::new([text("default_assignee")]))
                                .await?;
                            a.clone()
                        },
                        &world.name("builtins:str")?,
                    )
                    .await?
                {
                    {
                        let first_4 = world.call(&a, "strip", Args::default()).await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::None
                        }
                    }
                } else {
                    Val::None
                },
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.kanban_db_dispatch:count_running_tasks`
fn count_running_tasks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([text(
                                            "SELECT COUNT(*) FROM tasks WHERE status = 'running'",
                                        )]),
                                    )
                                    .await?,
                                "fetchone",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:count_running_tasks_other_boards`
fn count_running_tasks_other_boards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        let mut current_path = Val::None;
        let mut done_1 = block(async {
            current_path = call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                        "kanban_db_path",
                                        Args::default().with("board", board.clone()),
                                    )
                                    .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    current_path = Val::None;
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
        let mut boards = Val::None;
        let mut done_3 = block(async {
            boards = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "list_boards",
                    Args::default().with("include_archived", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut total = Val::Int(0);
        let mut path = Val::None;
        let mut resolved = Val::None;
        let mut other = Val::None;
        let mut each_5 = Each::of(world, &boards).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let meta = thing_6;
            let slug = {
                let first_7 = world.call(&meta, "get", Args::new([text("slug")])).await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    world
                        .get(
                            &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                            "DEFAULT_BOARD",
                        )
                        .await?
                }
            };
            let mut done_8 = block(async {
                path = world
                    .call(
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                "kanban_db_path",
                                Args::default().with("board", slug.clone()),
                            )
                            .await?,
                        "expanduser",
                        Args::default(),
                    )
                    .await?;
                resolved = call(
                    world,
                    "builtins:str",
                    Args::new([world.call(&path, "resolve", Args::default()).await?]),
                )
                .await?;
                if !current_path.is_none() && (equal(world, &resolved, &current_path).await?) {
                    return Ok(Flow::Continue);
                }
                if !(world
                    .is_true(&world.call(&path, "exists", Args::default()).await?)
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                other = world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kbc").await?,
                        "connect",
                        Args::default().with("board", slug.clone()),
                    )
                    .await?;
                let done_9 = block(async {
                    total = change(
                        world,
                        Op::Add,
                        &total,
                        &call(
                            world,
                            "hermes_cli.kanban_db_dispatch:count_running_tasks",
                            Args::new([other.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                let end_10 = block(async {
                    let scope_11 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_11).await?;
                    let done_12 = block(async {
                        world.call(&other, "close", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_11, done_12).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    Ok(Flow::Next)
                })
                .await?;
                match end_10 {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                match done_9? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_8 {
                let error_13 = error_13.clone();
                if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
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
        }
        Ok(total.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_memory_pressure_level`
fn memory_pressure_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut sample = locals.take("sample");
        if sample.is_none() {
            sample = call(
                world,
                "hermes_cli.kanban_db_dispatch:_system_memory_sample",
                Args::default(),
            )
            .await?;
        }
        if !world.is_true(&sample).await? {
            return Ok(text("unknown"));
        }
        let mut done_1 = block(async {
            let classify_pressure = world
                .look_up("gateway.memory_status:classify_pressure")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &classify_pressure,
                        "__call__",
                        Args::new([
                            world
                                .call(&sample, "get", Args::new([text("mem_available_kib")]))
                                .await?,
                            world
                                .call(&sample, "get", Args::new([text("mem_total_kib")]))
                                .await?,
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:dispatch_once`
fn dispatch_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let spawn_fn = locals.shared("spawn_fn");
        let ttl_seconds = locals.shared("ttl_seconds");
        let dry_run = locals.shared("dry_run");
        let max_spawn = locals.shared("max_spawn");
        let max_in_progress = locals.shared("max_in_progress");
        let failure_limit = locals.shared("failure_limit");
        let stale_timeout_seconds = locals.shared("stale_timeout_seconds");
        let board = locals.shared("board");
        let default_assignee = locals.shared("default_assignee");
        let max_in_progress_per_profile = locals.shared("max_in_progress_per_profile");
        let reconcile_orphans = locals.shared("reconcile_orphans");
        let locked_tick = world.closure(
            "hermes_cli.kanban_db_dispatch:dispatch_once.<locals>._locked_tick",
            &[],
            dispatch_once_locked_tick,
            vec![],
            &[
                ("board", &board),
                ("conn", &conn),
                ("default_assignee", &default_assignee),
                ("dry_run", &dry_run),
                ("failure_limit", &failure_limit),
                ("max_in_progress", &max_in_progress),
                ("max_in_progress_per_profile", &max_in_progress_per_profile),
                ("max_spawn", &max_spawn),
                ("reconcile_orphans", &reconcile_orphans),
                ("spawn_fn", &spawn_fn),
                ("stale_timeout_seconds", &stale_timeout_seconds),
                ("ttl_seconds", &ttl_seconds),
            ],
        );
        let mut db_path = Val::None;
        let mut result = Val::None;
        let mut done_1 = block(async {
            db_path = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "kanban_db_path",
                    Args::default().with("board", board.get()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    result = world
                        .call(&locked_tick, "__call__", Args::default())
                        .await?;
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                            "_fire_dispatch_tick_hook",
                            Args::new([result.clone()])
                                .with("board", board.get())
                                .with("dry_run", dry_run.get()),
                        )
                        .await?;
                    return Ok(Flow::Return(result.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_3 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kbc").await?,
                "_dispatch_tick_lock",
                Args::new([db_path.clone()]),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let held = entered_5;
            if !world.is_true(&held).await? {
                result = call(
                    world,
                    "hermes_cli.kanban_db_dispatch:DispatchResult",
                    Args::default().with("skipped_locked", Val::Bool(true)),
                )
                .await?;
            } else {
                result = world
                    .call(&locked_tick, "__call__", Args::default())
                    .await?;
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kbc").await?,
                        "_maybe_checkpoint_wal",
                        Args::new([conn.get(), db_path.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                "_fire_dispatch_tick_hook",
                Args::new([result.clone()])
                    .with("board", board.get())
                    .with("dry_run", dry_run.get()),
            )
            .await?;
        Ok(result.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:dispatch_once.<locals>._locked_tick`
fn dispatch_once_locked_tick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.shared("board");
        let conn = locals.shared("conn");
        let default_assignee = locals.shared("default_assignee");
        let dry_run = locals.shared("dry_run");
        let failure_limit = locals.shared("failure_limit");
        let max_in_progress = locals.shared("max_in_progress");
        let max_in_progress_per_profile = locals.shared("max_in_progress_per_profile");
        let max_spawn = locals.shared("max_spawn");
        let reconcile_orphans = locals.shared("reconcile_orphans");
        let spawn_fn = locals.shared("spawn_fn");
        let stale_timeout_seconds = locals.shared("stale_timeout_seconds");
        let ttl_seconds = locals.shared("ttl_seconds");
        call(
            world,
            "hermes_cli.kanban_db_dispatch:_dispatch_once_locked",
            Args::new([conn.get()])
                .with("spawn_fn", spawn_fn.get())
                .with("ttl_seconds", ttl_seconds.get())
                .with("dry_run", dry_run.get())
                .with("max_spawn", max_spawn.get())
                .with("max_in_progress", max_in_progress.get())
                .with("failure_limit", failure_limit.get())
                .with("stale_timeout_seconds", stale_timeout_seconds.get())
                .with("board", board.get())
                .with("default_assignee", default_assignee.get())
                .with(
                    "max_in_progress_per_profile",
                    max_in_progress_per_profile.get(),
                )
                .with("reconcile_orphans", reconcile_orphans.get()),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_dispatch_lane_task`
fn dispatch_lane_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        let assignee = locals.take("assignee");
        let result = locals.take("result");
        let lane = locals.take("lane");
        let dry_run = locals.take("dry_run");
        let ttl_seconds = locals.take("ttl_seconds");
        let board = locals.take("board");
        let failure_limit = locals.take("failure_limit");
        let spawn_fn = locals.take("spawn_fn");
        let per_profile_cap = locals.shared("per_profile_cap");
        let per_profile_running = locals.shared("per_profile_running");
        let task_id = item(world, &row, &text("id")).await?;
        let profile_exists = call(
            world,
            "hermes_cli.kanban_db_dispatch:_profile_exists_fn",
            Args::default(),
        )
        .await?;
        if !profile_exists.is_none()
            && !(world
                .is_true(
                    &world
                        .call(&profile_exists, "__call__", Args::new([assignee.clone()]))
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &world.get(&result, "skipped_nonspawnable").await?,
                    "append",
                    Args::new([task_id.clone()]),
                )
                .await?;
            if !world.is_true(&dry_run).await? {
                let scope_1 = world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "write_txn",
                        Args::new([conn.clone()]),
                    )
                    .await?;
                enter(world, &scope_1).await?;
                let done_2 = block(async {
let last = world.call(&world.call(&conn, "execute", Args::new([text("SELECT kind, payload FROM task_events WHERE task_id = ? ORDER BY created_at DESC, id DESC LIMIT 1"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
if last.is_none() || (!equal(world, &item(world, &last, &text("kind")).await?, &text("skipped_nonspawnable")).await?) || (!equal(world, &item(world, &last, &text("payload")).await?, &world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_json_or_null", Args::new([{ let new_4 = NewDict::default();
new_4.put(text("assignee"), assignee.clone());
new_4.done() }])).await?).await?) {
world.call(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_append_event", Args::new([conn.clone(), task_id.clone(), text("skipped_nonspawnable"), { let new_3 = NewDict::default();
new_3.put(text("assignee"), assignee.clone());
new_3.done() }])).await?;
}
Ok(Flow::Next)
}).await;
                match leave(world, &scope_1, done_2).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
            return Ok(Val::Bool(false));
        }
        if !per_profile_cap.get().is_none() {
            let current = world
                .call(
                    &per_profile_running.get(),
                    "get",
                    Args::new([assignee.clone(), Val::Int(0)]),
                )
                .await?;
            if ordered(
                world,
                &current,
                &per_profile_cap.get(),
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                world
                    .call(
                        &world.get(&result, "skipped_per_profile_capped").await?,
                        "append",
                        Args::new([Val::tuple([
                            task_id.clone(),
                            assignee.clone(),
                            current.clone(),
                        ])]),
                    )
                    .await?;
                return Ok(Val::Bool(false));
            }
        }
        let guard_reason = call(
            world,
            "hermes_cli.kanban_db_dispatch:check_respawn_guard",
            Args::new([conn.clone(), task_id.clone()]).with("lane", lane.clone()),
        )
        .await?;
        if !guard_reason.is_none() {
            world
                .call(
                    &world.get(&result, "respawn_guarded").await?,
                    "append",
                    Args::new([Val::tuple([task_id.clone(), guard_reason.clone()])]),
                )
                .await?;
            if !world.is_true(&dry_run).await? {
                let scope_5 = world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "write_txn",
                        Args::new([conn.clone()]),
                    )
                    .await?;
                enter(world, &scope_5).await?;
                let done_6 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                            "_append_event",
                            Args::new([conn.clone(), task_id.clone(), text("respawn_guarded"), {
                                let new_7 = NewDict::default();
                                new_7.put(text("reason"), guard_reason.clone());
                                new_7.done()
                            }]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_5, done_6).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
            return Ok(Val::Bool(false));
        }
        let count_spawn = world.closure(
            "hermes_cli.kanban_db_dispatch:_dispatch_lane_task.<locals>._count_spawn",
            &[],
            dispatch_lane_task_count_spawn,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[
                ("per_profile_cap", &per_profile_cap),
                ("per_profile_running", &per_profile_running),
            ],
        );
        if world.is_true(&dry_run).await? {
            world
                .call(
                    &world.get(&result, "spawned").await?,
                    "append",
                    Args::new([Val::tuple([task_id.clone(), assignee.clone(), text("")])]),
                )
                .await?;
            world
                .call(&count_spawn, "__call__", Args::new([assignee.clone()]))
                .await?;
            return Ok(Val::Bool(true));
        }
        let claim = if equal(world, &lane, &text("review")).await? {
            world
                .get(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "claim_review_task",
                )
                .await?
        } else {
            world
                .get(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "claim_task",
                )
                .await?
        };
        let claimed = world
            .call(
                &claim,
                "__call__",
                Args::new([conn.clone(), task_id.clone()])
                    .with("ttl_seconds", ttl_seconds.clone())
                    .with("expect_assignee", assignee.clone()),
            )
            .await?;
        if claimed.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut resolved_branch_name = Val::None;
        let mut workspace = Val::None;
        let mut exc = Val::None;
        let mut done_8 = block(async {
            resolved_branch_name = Val::None;
            if equal(
                world,
                &world.get(&claimed, "workspace_kind").await?,
                &text("worktree"),
            )
            .await?
            {
                let [part_9, part_10] = unpack(
                    world,
                    &world
                        .call(
                            &world.look_up("hermes_cli.kanban_db_dispatch:_kbw").await?,
                            "_resolve_worktree_workspace",
                            Args::new([claimed.clone()]).with("board", board.clone()),
                        )
                        .await?,
                )
                .await?;
                workspace = part_9;
                resolved_branch_name = part_10;
            } else {
                workspace = world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kbw").await?,
                        "resolve_workspace",
                        Args::new([claimed.clone()]).with("board", board.clone()),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_8 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_11.clone());
                done_8 = block(async {
                    if world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.kanban_db_dispatch:_record_task_failure",
                                Args::new([conn.clone(), world.get(&claimed, "id").await?, {
                                    let mut shown_12 = String::new();
                                    shown_12.push_str("workspace: ");
                                    shown_12 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_12)
                                }])
                                .with("outcome", text("spawn_failed"))
                                .with("failure_limit", failure_limit.clone())
                                .with("release_claim", Val::Bool(true))
                                .with("end_run", Val::Bool(true)),
                            )
                            .await?,
                        )
                        .await?
                    {
                        world
                            .call(
                                &world.get(&result, "auto_blocked").await?,
                                "append",
                                Args::new([world.get(&claimed, "id").await?]),
                            )
                            .await?;
                    }
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kbw").await?,
                "set_workspace_path",
                Args::new([
                    conn.clone(),
                    world.get(&claimed, "id").await?,
                    call(world, "builtins:str", Args::new([workspace.clone()])).await?,
                ]),
            )
            .await?;
        if equal(
            world,
            &world.get(&claimed, "workspace_kind").await?,
            &text("worktree"),
        )
        .await?
        {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kbw").await?,
                    "set_branch_name",
                    Args::new([conn.clone(), world.get(&claimed, "id").await?, {
                        let first_16 = resolved_branch_name.clone();
                        if world.is_true(&first_16).await? {
                            first_16
                        } else {
                            {
                                let first_14 = world
                                    .call(
                                        &{
                                            let first_15 =
                                                world.get(&claimed, "branch_name").await?;
                                            if world.is_true(&first_15).await? {
                                                first_15
                                            } else {
                                                text("")
                                            }
                                        },
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?;
                                if world.is_true(&first_14).await? {
                                    first_14
                                } else {
                                    {
                                        let mut shown_13 = String::new();
                                        shown_13.push_str("wt/");
                                        shown_13 += &shown(
                                            world,
                                            &world.get(&claimed, "id").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_13)
                                    }
                                }
                            }
                        }
                    }]),
                )
                .await?;
        }
        world
            .call(
                &world.look_up("hermes_cli.kanban_db_dispatch:_kbw").await?,
                "_maybe_emit_scratch_tip",
                Args::new([
                    conn.clone(),
                    world.get(&claimed, "id").await?,
                    world.get(&claimed, "workspace_kind").await?,
                ]),
            )
            .await?;
        if equal(world, &lane, &text("review")).await? {
            world
                .set(
                    &claimed,
                    "skills",
                    call(
                        world,
                        "builtins:list",
                        Args::new([world
                            .call(
                                &world.name("builtins:dict")?,
                                "fromkeys",
                                Args::new([list({
                                    let mut all_17 = Vec::new();
                                    all_17.extend(
                                        world
                                            .items(&{
                                                let first_18 =
                                                    world.get(&claimed, "skills").await?;
                                                if world.is_true(&first_18).await? {
                                                    first_18
                                                } else {
                                                    list(vec![])
                                                }
                                            })
                                            .await?,
                                    );
                                    all_17.push(text("sdlc-review"));
                                    all_17
                                })]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?;
        }
        let mut done_19 = block(async {
            let pid = world
                .call(
                    &if !spawn_fn.is_none() {
                        spawn_fn.clone()
                    } else {
                        world
                            .look_up("hermes_cli.kanban_db_dispatch:_default_spawn")
                            .await?
                    },
                    "__call__",
                    Args::new([
                        claimed.clone(),
                        call(world, "builtins:str", Args::new([workspace.clone()])).await?,
                    ])
                    .with("board", board.clone()),
                )
                .await?;
            if world.is_true(&pid).await? {
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_set_worker_pid",
                    Args::new([
                        conn.clone(),
                        world.get(&claimed, "id").await?,
                        call(world, "builtins:int", Args::new([pid.clone()])).await?,
                    ])
                    .with("run_id", world.get(&claimed, "current_run_id").await?)
                    .with("claim_lock", world.get(&claimed, "claim_lock").await?),
                )
                .await?;
            }
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "_fire_worker_spawned_hook",
                    Args::new([
                        conn.clone(),
                        claimed.clone(),
                        call(world, "builtins:str", Args::new([workspace.clone()])).await?,
                        pid.clone(),
                    ])
                    .with("board", board.clone()),
                )
                .await?;
            world
                .call(
                    &world.get(&result, "spawned").await?,
                    "append",
                    Args::new([Val::tuple([
                        world.get(&claimed, "id").await?,
                        {
                            let first_20 = world.get(&claimed, "assignee").await?;
                            if world.is_true(&first_20).await? {
                                first_20
                            } else {
                                text("")
                            }
                        },
                        call(world, "builtins:str", Args::new([workspace.clone()])).await?,
                    ])]),
                )
                .await?;
            world
                .call(
                    &count_spawn,
                    "__call__",
                    Args::new([world.get(&claimed, "assignee").await?]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_21) = &done_19 {
            let error_21 = error_21.clone();
            if takes(world, &error_21, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_21.clone());
                done_19 = block(async {
let profileconfigunavailable = world.look_up("hermes_cli.kanban_worker_preflight:ProfileConfigUnavailable").await?;
let restartsafescopeunavailable = world.look_up("gateway.systemd_scope:RestartSafeScopeUnavailable").await?;
let infrastructure = Val::Bool(world.is_instance(&exc, &Val::tuple([restartsafescopeunavailable.clone(), profileconfigunavailable.clone()])).await?);
if world.is_true(&infrastructure).await? {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "warning", Args::new([text("kanban dispatcher: spawn of %s deferred, host cannot place the worker: %s"), world.get(&claimed, "id").await?, exc.clone()])).await?;
}
if world.is_true(&call(world, "hermes_cli.kanban_db_dispatch:_record_task_failure", Args::new([conn.clone(), world.get(&claimed, "id").await?, call(world, "builtins:str", Args::new([exc.clone()])).await?]).with("outcome", text("spawn_failed")).with("failure_limit", failure_limit.clone()).with("release_claim", Val::Bool(true)).with("end_run", Val::Bool(true)).with("infrastructure", infrastructure.clone())).await?).await? {
world.call(&world.get(&result, "auto_blocked").await?, "append", Args::new([world.get(&claimed, "id").await?])).await?;
}
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_19? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:_dispatch_lane_task.<locals>._count_spawn`
fn dispatch_lane_task_count_spawn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let per_profile_cap = locals.shared("per_profile_cap");
        let per_profile_running = locals.shared("per_profile_running");
        if !per_profile_cap.get().is_none() && world.is_true(&name).await? {
            let new_1 = op(
                world,
                Op::Add,
                &world
                    .call(
                        &per_profile_running.get(),
                        "get",
                        Args::new([name.clone(), Val::Int(0)]),
                    )
                    .await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &per_profile_running.get(), &name, new_1).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:_run_reclaim_phase`
fn run_reclaim_phase(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let result = locals.take("result");
        let stale_timeout_seconds = locals.take("stale_timeout_seconds");
        let failure_limit = locals.take("failure_limit");
        let reconcile_orphans = locals.take("reconcile_orphans");
        let board = locals.take("board");
        call(
            world,
            "hermes_cli.kanban_db_dispatch:reap_worker_zombies",
            Args::default(),
        )
        .await?;
        world
            .set(
                &result,
                "reaped_terminal_workers",
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:reap_terminal_workers",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &result,
                "reclaimed",
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "release_stale_claims",
                        Args::new([conn.clone()]).with("failure_limit", failure_limit.clone()),
                    )
                    .await?,
            )
            .await?;
        if world.is_true(&reconcile_orphans).await? {
            world
                .set(
                    &result,
                    "reconciled_orphans",
                    call(
                        world,
                        "hermes_cli.kanban_db_dispatch:reconcile_orphaned_running",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                )
                .await?;
        }
        world
            .set(
                &result,
                "stale",
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:detect_stale_running",
                    Args::new([conn.clone()])
                        .with("stale_timeout_seconds", stale_timeout_seconds.clone()),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &result,
                "crashed",
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:detect_crashed_workers",
                    Args::new([conn.clone()]).with("board", board.clone()),
                )
                .await?,
            )
            .await?;
        world
            .call(
                &world.get(&result, "auto_blocked").await?,
                "extend",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world
                            .look_up("hermes_cli.kanban_db_dispatch:detect_crashed_workers")
                            .await?,
                        text("_last_auto_blocked"),
                        list(vec![]),
                    ]),
                )
                .await?]),
            )
            .await?;
        world
            .call(
                &world.get(&result, "rate_limited").await?,
                "extend",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world
                            .look_up("hermes_cli.kanban_db_dispatch:detect_crashed_workers")
                            .await?,
                        text("_last_rate_limited"),
                        list(vec![]),
                    ]),
                )
                .await?]),
            )
            .await?;
        world
            .set(
                &result,
                "timed_out",
                call(
                    world,
                    "hermes_cli.kanban_db_dispatch:enforce_max_runtime",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &result,
                "promoted",
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "recompute_ready",
                        Args::new([conn.clone()]).with("failure_limit", failure_limit.clone()),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:_tick_spawn_budget`
fn tick_spawn_budget(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let result = locals.take("result");
        let max_spawn = locals.take("max_spawn");
        let max_in_progress = locals.take("max_in_progress");
        let board = locals.take("board");
        let mut running_count = Val::Int(0);
        let mut spawn_budget = Val::None;
        if !max_spawn.is_none() || !max_in_progress.is_none() {
            running_count = call(
                world,
                "hermes_cli.kanban_db_dispatch:count_running_tasks",
                Args::new([conn.clone()]),
            )
            .await?;
        }
        if !max_spawn.is_none() {
            if ordered(world, &running_count, &max_spawn, std::cmp::Ordering::is_ge).await? {
                return Ok(Val::tuple([Val::Bool(false), Val::None]));
            }
            spawn_budget = op(world, Op::Sub, &max_spawn, &running_count).await?;
        }
        if !max_in_progress.is_none() {
            let total_running = op(
                world,
                Op::Add,
                &running_count,
                &call(
                    world,
                    "hermes_cli.kanban_db_dispatch:count_running_tasks_other_boards",
                    Args::new([board.clone()]),
                )
                .await?,
            )
            .await?;
            if ordered(
                world,
                &total_running,
                &max_in_progress,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(Val::tuple([Val::Bool(false), Val::None]));
            }
            let remaining = op(world, Op::Sub, &max_in_progress, &total_running).await?;
            if spawn_budget.is_none()
                || (ordered(world, &spawn_budget, &remaining, std::cmp::Ordering::is_gt).await?)
            {
                spawn_budget = remaining.clone();
            }
        }
        let pressure = call(
            world,
            "hermes_cli.kanban_db_dispatch:_memory_pressure_level",
            Args::default(),
        )
        .await?;
        if equal(world, &pressure, &text("critical")).await? {
            world
                .set(&result, "memory_pressure", pressure.clone())
                .await?;
            world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "warning", Args::new([text("kanban dispatch: system memory pressure is critical; spawning no new workers this tick (deferred, not dropped)")])).await?;
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        if equal(world, &pressure, &text("elevated")).await? {
            world
                .set(&result, "memory_pressure", pressure.clone())
                .await?;
            if spawn_budget.is_none()
                || (ordered(
                    world,
                    &spawn_budget,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "warning", Args::new([text("kanban dispatch: system memory pressure is elevated; limiting to at most 1 new worker this tick")])).await?;
                spawn_budget = Val::Int(1);
            }
        }
        Ok(Val::tuple([Val::Bool(true), spawn_budget.clone()]))
    })
}

/// `hermes_cli.kanban_db_dispatch:_lane_rows`
fn lane_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let status = locals.take("status");
        world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("SELECT id, assignee FROM tasks WHERE status = '");
                            shown_1 += &shown(world, &status, ' ', "").await?;
                            shown_1.push_str(
                                "' AND claim_lock IS NULL ORDER BY priority DESC, created_at ASC",
                            );
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_any_spawnable_review`
fn any_spawnable_review(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let review_rows = locals.take("review_rows");
        let per_profile_cap = locals.take("per_profile_cap");
        let per_profile_running = locals.take("per_profile_running");
        if !world.is_true(&review_rows).await? {
            return Ok(Val::Bool(false));
        }
        let profile_exists = call(
            world,
            "hermes_cli.kanban_db_dispatch:_profile_exists_fn",
            Args::default(),
        )
        .await?;
        let running = {
            let first_1 = per_profile_running.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let mut each_2 = Each::of(world, &review_rows).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let row = thing_3;
            let assignee = item(world, &row, &text("assignee")).await?;
            if !world.is_true(&assignee).await? {
                continue;
            }
            if !profile_exists.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(&profile_exists, "__call__", Args::new([assignee.clone()]))
                            .await?,
                    )
                    .await?)
            {
                continue;
            }
            if !per_profile_cap.is_none()
                && (ordered(
                    world,
                    &world
                        .call(&running, "get", Args::new([assignee.clone(), Val::Int(0)]))
                        .await?,
                    &per_profile_cap,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                continue;
            }
            if call(
                world,
                "hermes_cli.kanban_db_dispatch:check_respawn_guard",
                Args::new([conn.clone(), item(world, &row, &text("id")).await?])
                    .with("lane", text("review")),
            )
            .await?
            .is_none()
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.kanban_db_dispatch:_resolve_default_assignee`
fn resolve_default_assignee(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_assignee = locals.take("default_assignee");
        let name = {
            let first_1 = world
                .call(
                    &{
                        let first_2 = default_assignee.clone();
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
        if world.is_true(&name).await? {
            let profile_exists = call(
                world,
                "hermes_cli.kanban_db_dispatch:_profile_exists_fn",
                Args::default(),
            )
            .await?;
            if !profile_exists.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(&profile_exists, "__call__", Args::new([name.clone()]))
                            .await?,
                    )
                    .await?)
            {
                return Ok(Val::None);
            }
        }
        Ok(name.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_dispatch_once_locked`
fn dispatch_once_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let spawn_fn = locals.take("spawn_fn");
        let ttl_seconds = locals.take("ttl_seconds");
        let dry_run = locals.take("dry_run");
        let max_spawn = locals.take("max_spawn");
        let max_in_progress = locals.take("max_in_progress");
        let failure_limit = locals.take("failure_limit");
        let stale_timeout_seconds = locals.take("stale_timeout_seconds");
        let board = locals.take("board");
        let mut default_assignee = locals.take("default_assignee");
        let max_in_progress_per_profile = locals.take("max_in_progress_per_profile");
        let reconcile_orphans = locals.take("reconcile_orphans");
        let result = call(
            world,
            "hermes_cli.kanban_db_dispatch:DispatchResult",
            Args::default(),
        )
        .await?;
        call(
            world,
            "hermes_cli.kanban_db_dispatch:_run_reclaim_phase",
            Args::new([conn.clone(), result.clone()])
                .with("stale_timeout_seconds", stale_timeout_seconds.clone())
                .with("failure_limit", failure_limit.clone())
                .with("reconcile_orphans", reconcile_orphans.clone())
                .with("board", board.clone()),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_dispatch:_tick_spawn_budget",
                Args::new([conn.clone(), result.clone()])
                    .with("max_spawn", max_spawn.clone())
                    .with("max_in_progress", max_in_progress.clone())
                    .with("board", board.clone()),
            )
            .await?,
        )
        .await?;
        let may_spawn = part_1;
        let spawn_budget = part_2;
        if !world.is_true(&may_spawn).await? {
            return Ok(result.clone());
        }
        let ready_rows = call(
            world,
            "hermes_cli.kanban_db_dispatch:_lane_rows",
            Args::new([conn.clone(), text("ready")]),
        )
        .await?;
        let review_rows = if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_dispatch:review_dispatch_enabled",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.kanban_db_dispatch:_lane_rows",
                Args::new([conn.clone(), text("review")]),
            )
            .await?
        } else {
            list(vec![])
        };
        let per_profile_cap = if world
            .is_instance(&max_in_progress_per_profile, &world.name("builtins:int")?)
            .await?
            && (ordered(
                world,
                &max_in_progress_per_profile,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            max_in_progress_per_profile.clone()
        } else {
            Val::None
        };
        let per_profile_running = NewDict::default().done();
        if !per_profile_cap.is_none() {
            let mut each_3 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT assignee, COUNT(*) AS n FROM tasks WHERE status = 'running' AND assignee IS NOT NULL GROUP BY assignee")])).await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let prow = thing_4;
                let new_5 = call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &prow, &text("n")).await?]),
                )
                .await?;
                put_item(
                    world,
                    &per_profile_running,
                    &item(world, &prow, &text("assignee")).await?,
                    new_5,
                )
                .await?;
            }
        }
        let mut ready_budget = spawn_budget.clone();
        if !spawn_budget.is_none()
            && (ordered(
                world,
                &spawn_budget,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_any_spawnable_review",
                        Args::new([conn.clone(), review_rows.clone()])
                            .with("per_profile_cap", per_profile_cap.clone())
                            .with("per_profile_running", per_profile_running.clone()),
                    )
                    .await?,
                )
                .await?
        {
            ready_budget = call(
                world,
                "builtins:max",
                Args::new([
                    op(world, Op::Sub, &spawn_budget, &Val::Int(1)).await?,
                    Val::Int(0),
                ]),
            )
            .await?;
        }
        let lane_kwargs = call(
            world,
            "builtins:dict",
            Args::default()
                .with("dry_run", dry_run.clone())
                .with("ttl_seconds", ttl_seconds.clone())
                .with("board", board.clone())
                .with("failure_limit", failure_limit.clone())
                .with("spawn_fn", spawn_fn.clone())
                .with("per_profile_cap", per_profile_cap.clone())
                .with("per_profile_running", per_profile_running.clone()),
        )
        .await?;
        default_assignee = call(
            world,
            "hermes_cli.kanban_db_dispatch:_resolve_default_assignee",
            Args::new([default_assignee.clone()]),
        )
        .await?;
        let mut spawned = Val::Int(0);
        let mut row = Val::None;
        let mut each_6 = Each::of(world, &ready_rows).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            row = thing_7;
            if !ready_budget.is_none()
                && (ordered(world, &spawned, &ready_budget, std::cmp::Ordering::is_ge).await?)
            {
                break;
            }
            let mut row_assignee = item(world, &row, &text("assignee")).await?;
            if !world.is_true(&row_assignee).await? {
                row_assignee = world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kbda").await?,
                        "fill_default_assignee",
                        Args::new([
                            conn.clone(),
                            item(world, &row, &text("id")).await?,
                            default_assignee.clone(),
                            result.clone(),
                        ])
                        .with("dry_run", dry_run.clone()),
                    )
                    .await?;
                if !world.is_true(&row_assignee).await? {
                    continue;
                }
            }
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_dispatch_lane_task",
                        Args::new([
                            conn.clone(),
                            row.clone(),
                            row_assignee.clone(),
                            result.clone(),
                        ])
                        .with("lane", text("ready"))
                        .all_named(&lane_kwargs, world)
                        .await?,
                    )
                    .await?,
                )
                .await?
            {
                spawned = change(world, Op::Add, &spawned, &Val::Int(1)).await?;
            }
        }
        let mut each_8 = Each::of(world, &review_rows).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            row = thing_9;
            if !spawn_budget.is_none()
                && (ordered(world, &spawned, &spawn_budget, std::cmp::Ordering::is_ge).await?)
            {
                break;
            }
            if !(world
                .is_true(&item(world, &row, &text("assignee")).await?)
                .await?)
            {
                world
                    .call(
                        &world.get(&result, "skipped_unassigned").await?,
                        "append",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?;
                continue;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_dispatch_lane_task",
                        Args::new([
                            conn.clone(),
                            row.clone(),
                            item(world, &row, &text("assignee")).await?,
                            result.clone(),
                        ])
                        .with("lane", text("review"))
                        .all_named(&lane_kwargs, world)
                        .await?,
                    )
                    .await?,
                )
                .await?
            {
                spawned = change(world, Op::Add, &spawned, &Val::Int(1)).await?;
            }
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.kanban_db_dispatch:_positive_int`
fn positive_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        let minimum = locals.take("minimum");
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = call(world, "builtins:int", Args::new([value.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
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
        Ok(
            if ordered(world, &parsed, &minimum, std::cmp::Ordering::is_ge).await? {
                parsed.clone()
            } else {
                default.clone()
            },
        )
    })
}

/// `hermes_cli.kanban_db_dispatch:_module_hermes_argv`
fn module_hermes_argv(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(list(vec![
            world.look_up("sys:executable").await?,
            text("-m"),
            text("hermes_cli.main"),
        ]))
    })
}

/// `hermes_cli.kanban_db_dispatch:_absolute_hermes_path`
fn absolute_hermes_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let expanded = call(world, "posixpath:expanduser", Args::new([path.clone()])).await?;
        Ok(
            if world
                .is_true(&call(world, "posixpath:isabs", Args::new([expanded.clone()])).await?)
                .await?
            {
                expanded.clone()
            } else {
                call(world, "posixpath:abspath", Args::new([expanded.clone()])).await?
            },
        )
    })
}

/// `hermes_cli.kanban_db_dispatch:_looks_like_path`
fn looks_like_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let expanded = call(world, "posixpath:expanduser", Args::new([value.clone()])).await?;
        Ok({
            let first_4 = world
                .call(&expanded, "startswith", Args::new([text("~")]))
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let first_3 =
                        call(world, "posixpath:isabs", Args::new([expanded.clone()])).await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        {
                            let first_2 = call(
                                world,
                                "builtins:bool",
                                Args::new([call(
                                    world,
                                    "posixpath:dirname",
                                    Args::new([expanded.clone()]),
                                )
                                .await?]),
                            )
                            .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                {
                                    let first_1 =
                                        Val::Bool(contains(world, &expanded, &text("\\")).await?);
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        call(
                                            world,
                                            "builtins:bool",
                                            Args::new([call(
                                                world,
                                                "re:match",
                                                Args::new([text("^[A-Za-z]:"), expanded.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?
                                    }
                                }
                            }
                        }
                    }
                }
            }
        })
    })
}

/// `hermes_cli.kanban_db_dispatch:_is_windows_batch_shim`
fn is_windows_batch_shim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        world
            .call(
                &world.call(&path, "lower", Args::default()).await?,
                "endswith",
                Args::new([Val::tuple([text(".cmd"), text(".bat")])]),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_path_search_names`
fn path_search_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        if !(world
            .is_true(
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_IS_WINDOWS",
                    )
                    .await?,
            )
            .await?)
            || world
                .is_true(
                    &item(
                        world,
                        &call(world, "posixpath:splitext", Args::new([command.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(list(vec![command.clone()]));
        }
        let raw = {
            let first_1 = call(world, "os:environ.get", Args::new([text("PATHEXT")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text(".COM;.EXE;.BAT;.CMD")
            }
        };
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &world.call(&raw, "split", Args::new([text(";")])).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let ext = thing_4;
                if !world.is_true(&ext).await? {
                    continue;
                }
                all_2.push(op(world, Op::Add, &command, &ext).await?);
            }
            all_2
        }))
    })
}

/// `hermes_cli.kanban_db_dispatch:_safe_which_no_cwd`
fn safe_which_no_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let mut name = Val::None;
        let mut candidate = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &call(world, "os:environ.get", Args::new([text("PATH"), text("")])).await?,
                    "split",
                    Args::new([world.look_up("os:pathsep").await?]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let raw_dir = thing_2;
            if !world.is_true(&raw_dir).await? || (equal(world, &raw_dir, &text(".")).await?) {
                continue;
            }
            let directory =
                call(world, "posixpath:expanduser", Args::new([raw_dir.clone()])).await?;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_path_search_names",
                    Args::new([command.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                name = thing_4;
                candidate = call(
                    world,
                    "posixpath:join",
                    Args::new([directory.clone(), name.clone()]),
                )
                .await?;
                if world
                    .is_true(
                        &call(world, "posixpath:isfile", Args::new([candidate.clone()])).await?,
                    )
                    .await?
                    && (world
                        .is_true(
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                    "_IS_WINDOWS",
                                )
                                .await?,
                        )
                        .await?
                        || world
                            .is_true(
                                &call(
                                    world,
                                    "os:access",
                                    Args::new([candidate.clone(), world.look_up("os:X_OK").await?]),
                                )
                                .await?,
                            )
                            .await?)
                {
                    return Ok(candidate.clone());
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:_hermes_path_argv`
fn hermes_path_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if world
            .is_true(
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_IS_WINDOWS",
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_is_windows_batch_shim",
                        Args::new([path.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return call(
                world,
                "hermes_cli.kanban_db_dispatch:_module_hermes_argv",
                Args::default(),
            )
            .await;
        }
        Ok(list(vec![
            call(
                world,
                "hermes_cli.kanban_db_dispatch:_absolute_hermes_path",
                Args::new([path.clone()]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.kanban_db_dispatch:_resolve_hermes_argv`
fn resolve_hermes_argv(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let importlib = world.look_up("importlib").await?;
        let shutil = world.look_up("shutil").await?;
        let env_bin = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_BIN"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if world.is_true(&env_bin).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_looks_like_path",
                        Args::new([env_bin.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_hermes_path_argv",
                    Args::new([env_bin.clone()]),
                )
                .await;
            }
            let resolved_env_bin = call(
                world,
                "hermes_cli.kanban_db_dispatch:_safe_which_no_cwd",
                Args::new([env_bin.clone()]),
            )
            .await?;
            if world.is_true(&resolved_env_bin).await? {
                return call(
                    world,
                    "hermes_cli.kanban_db_dispatch:_hermes_path_argv",
                    Args::new([resolved_env_bin.clone()]),
                )
                .await;
            }
            return call(
                world,
                "hermes_cli.kanban_db_dispatch:_module_hermes_argv",
                Args::default(),
            )
            .await;
        }
        let mut done_1 = block(async {
            if !world
                .call(
                    &world.get(&importlib, "util").await?,
                    "find_spec",
                    Args::new([text("hermes_cli")]),
                )
                .await?
                .is_none()
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.kanban_db_dispatch:_module_hermes_argv",
                        Args::default(),
                    )
                    .await?,
                ));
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
        let hermes_bin = if world
            .is_true(
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_IS_WINDOWS",
                    )
                    .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.kanban_db_dispatch:_safe_which_no_cwd",
                Args::new([text("hermes")]),
            )
            .await?
        } else {
            world
                .call(&shutil, "which", Args::new([text("hermes")]))
                .await?
        };
        if world.is_true(&hermes_bin).await? {
            return call(
                world,
                "hermes_cli.kanban_db_dispatch:_hermes_path_argv",
                Args::new([hermes_bin.clone()]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.kanban_db_dispatch:_module_hermes_argv",
            Args::default(),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_worker_terminal_timeout_env`
fn worker_terminal_timeout_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let max_runtime_seconds = locals.take("max_runtime_seconds");
        let current_timeout = locals.take("current_timeout");
        if max_runtime_seconds.is_none() {
            return Ok(Val::None);
        }
        let mut runtime = Val::None;
        let mut done_1 = block(async {
            runtime = call(
                world,
                "builtins:int",
                Args::new([max_runtime_seconds.clone()]),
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
                    world.name("builtins:TypeError")?,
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
        if ordered(world, &runtime, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::None);
        }
        let desired = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(1),
                op(
                    world,
                    Op::Sub,
                    &runtime,
                    &world
                        .look_up(
                            "hermes_cli.kanban_db_dispatch:KANBAN_TERMINAL_TIMEOUT_GRACE_SECONDS",
                        )
                        .await?,
                )
                .await?,
            ]),
        )
        .await?;
        let mut existing = Val::None;
        let mut done_3 = block(async {
            existing = if world.is_true(&current_timeout).await? {
                call(
                    world,
                    "builtins:int",
                    Args::new([world
                        .call(
                            &call(world, "builtins:str", Args::new([current_timeout.clone()]))
                                .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?
            } else {
                Val::Int(0)
            };
            Ok(Flow::Next)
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
                    existing = Val::Int(0);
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
        if ordered(world, &existing, &desired, std::cmp::Ordering::is_ge).await? {
            return Ok(Val::None);
        }
        call(world, "builtins:str", Args::new([desired.clone()])).await
    })
}

/// `hermes_cli.kanban_db_dispatch:_worker_profile_scope`
fn worker_profile_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let bind_profile_scope = world
            .look_up("agent.runtime_scope:bind_profile_scope")
            .await?;
        let scope_1 = world
            .call(
                &bind_profile_scope,
                "__call__",
                Args::new([hermes_home.clone()]).with("hydrate_secrets", Val::Bool(false)),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            locals.give(Val::None).await?;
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

/// `hermes_cli.kanban_db_dispatch:_resolve_worker_cli_toolsets`
fn resolve_worker_cli_toolsets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        if !world.is_true(&hermes_home).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let get_platform_tools = world.look_up("tools.toolsets:_get_platform_tools").await?;
            let mut toolsets = Val::None;
            let scope_2 = call(
                world,
                "hermes_cli.kanban_db_dispatch:_worker_profile_scope",
                Args::new([hermes_home.clone()]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let cfg = world
                    .call(&load_config, "__call__", Args::default())
                    .await?;
                toolsets = call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .call(
                            &get_platform_tools,
                            "__call__",
                            Args::new([cfg.clone(), text("cli")]),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return({
                let first_4 = toolsets.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::None
                }
            }));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
world.call(&world.get(&world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?, "_log").await?, "debug", Args::new([text("kanban worker: could not resolve CLI toolsets for HERMES_HOME=%r (%s)"), hermes_home.clone(), exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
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

/// `hermes_cli.kanban_db_dispatch:_retag_legacy_worker_sessions`
fn retag_legacy_worker_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let workspaces_root_path = locals.take("workspaces_root_path");
        if contains(
            world,
            &world
                .look_up("hermes_cli.kanban_db_dispatch:_retagged_workspace_roots")
                .await?,
            &workspaces_root_path,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let open_persistence = world
                .look_up("persistence_assembly:open_persistence")
                .await?;
            let profile_scope = world.look_up("persistence_assembly:profile_scope").await?;
            let store = world
                .call(
                    &open_persistence,
                    "__call__",
                    Args::new([world
                        .call(&profile_scope, "__call__", Args::default())
                        .await?]),
                )
                .await?;
            let done_2 = block(async {
                world
                    .call(
                        &world.get(&store, "sessions").await?,
                        "retag_worker_sessions",
                        Args::new([workspaces_root_path.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            let end_3 = block(async {
                world.call(&store, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_3 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_db_dispatch:_retagged_workspace_roots")
                        .await?,
                    "add",
                    Args::new([workspaces_root_path.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                    "_log",
                                )
                                .await?,
                            "debug",
                            Args::new([
                                text("kanban worker: legacy session retag skipped (%s)"),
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

/// `hermes_cli.kanban_db_dispatch:_worker_argv`
fn worker_argv(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(list(vec![
            world.look_up("sys:executable").await?,
            text("-P"),
            text("-m"),
            text("hermes_cli.kanban_worker_client"),
        ]))
    })
}

/// `hermes_cli.kanban_db_dispatch:_restart_safe_worker_argv`
fn restart_safe_worker_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let command = locals.take("command");
        let restart_safe_gateway_child_argv = world
            .look_up("gateway.systemd_scope:restart_safe_gateway_child_argv")
            .await?;
        if world.get(&task, "current_run_id").await?.is_none() {
            let dispatch = world
                .call(
                    &restart_safe_gateway_child_argv,
                    "__call__",
                    Args::new([command.clone()])
                        .with("unit_suffix", {
                            let mut shown_1 = String::new();
                            shown_1.push_str("kanban-");
                            shown_1 +=
                                &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                            shown_1.push_str("-run-missing");
                            Val::from(shown_1)
                        })
                        .with("require_restart_safe_scope", Val::Bool(true))
                        .with("outlives_parent", Val::Bool(true)),
                )
                .await?;
            if !equal(
                world,
                &world.get(&dispatch, "mode").await?,
                &text("in_process"),
            )
            .await?
            {
                return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("cannot create restart-safe systemd scope for Kanban worker: the claimed task has no current run id")])).await?).await);
            }
            return Ok(command.clone());
        }
        world
            .get(
                &world
                    .call(
                        &restart_safe_gateway_child_argv,
                        "__call__",
                        Args::new([command.clone()])
                            .with("unit_suffix", {
                                let mut shown_2 = String::new();
                                shown_2.push_str("kanban-");
                                shown_2 +=
                                    &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                                shown_2.push_str("-run-");
                                shown_2 += &shown(
                                    world,
                                    &world.get(&task, "current_run_id").await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_2)
                            })
                            .with("require_restart_safe_scope", Val::Bool(true))
                            .with("outlives_parent", Val::Bool(true)),
                    )
                    .await?,
                "argv",
            )
            .await
    })
}

/// `hermes_cli.kanban_db_dispatch:_default_spawn`
fn default_spawn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let workspace = locals.take("workspace");
        let board = locals.take("board");
        if !(world.is_true(&world.get(&task, "assignee").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("task ");
                        shown_1 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                        shown_1.push_str(" has no assignee");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let refuse_unresolved_model = world
            .look_up("hermes_cli.kanban_worker_preflight:refuse_unresolved_model")
            .await?;
        world
            .call(
                &refuse_unresolved_model,
                "__call__",
                Args::new([task.clone(), workspace.clone(), board.clone()]),
            )
            .await?;
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        let resolve_profile_env = world
            .look_up("hermes_cli.profiles:resolve_profile_env")
            .await?;
        let profile_arg = world
            .call(
                &normalize_profile_name,
                "__call__",
                Args::new([world.get(&task, "assignee").await?]),
            )
            .await?;
        let is_multiplex_active = world
            .look_up("agent.secret_scope:is_multiplex_active")
            .await?;
        let worker_client_env = world
            .look_up("hermes_cli.kanban_worker_env:worker_client_env")
            .await?;
        let is_routed_home = world
            .look_up("terminal_backends.local:_is_routed_home")
            .await?;
        let build_subprocess_env = world
            .look_up("terminal_backends.local:build_subprocess_env")
            .await?;
        let mut profile_home = Val::None;
        let mut done_2 = block(async {
            profile_home = world
                .call(
                    &resolve_profile_env,
                    "__call__",
                    Args::new([profile_arg.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:FileNotFoundError")?).await? {
                done_2 = block(async {
                    profile_home = Val::None;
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
        let routed = {
            let first_4 = call(world, "builtins:bool", Args::new([profile_home.clone()])).await?;
            if world.is_true(&first_4).await? {
                world
                    .call(
                        &is_routed_home,
                        "__call__",
                        Args::new([profile_home.clone()]),
                    )
                    .await?
            } else {
                first_4
            }
        };
        let mut env = Val::None;
        let scope_5 = if world.is_true(&profile_home).await? {
            call(
                world,
                "hermes_cli.kanban_db_dispatch:_worker_profile_scope",
                Args::new([profile_home.clone()]),
            )
            .await?
        } else {
            call(world, "contextlib:nullcontext", Args::default()).await?
        };
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            env = world
                .call(
                    &build_subprocess_env,
                    "__call__",
                    Args::default()
                        .with("scrub_secrets", {
                            let first_7 = world
                                .call(&is_multiplex_active, "__call__", Args::default())
                                .await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                routed.clone()
                            }
                        })
                        .with("inherit_profile_home", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&routed).await? {
            env = world
                .call(
                    &worker_client_env,
                    "__call__",
                    Args::new([env.clone(), profile_home.clone()]),
                )
                .await?;
        }
        let var_map = world.look_up("gateway.session_context:_VAR_MAP").await?;
        let mut each_8 = Each::of(world, &var_map).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let key = thing_9;
            world
                .call(&env, "pop", Args::new([key.clone(), Val::None]))
                .await?;
        }
        if world.is_true(&profile_home).await? {
            put_item(world, &env, &text("HERMES_HOME"), profile_home.clone()).await?;
        }
        if world.is_true(&world.get(&task, "tenant").await?).await? {
            put_item(
                world,
                &env,
                &text("HERMES_TENANT"),
                world.get(&task, "tenant").await?,
            )
            .await?;
        }
        put_item(
            world,
            &env,
            &text("HERMES_KANBAN_TASK"),
            world.get(&task, "id").await?,
        )
        .await?;
        put_item(
            world,
            &env,
            &text("HERMES_KANBAN_WORKSPACE"),
            workspace.clone(),
        )
        .await?;
        put_item(world, &env, &text("HERMES_SESSION_SOURCE"), text("kanban")).await?;
        if world.is_true(&workspace).await?
            && world
                .is_true(&call(world, "posixpath:isabs", Args::new([workspace.clone()])).await?)
                .await?
            && world
                .is_true(&call(world, "posixpath:isdir", Args::new([workspace.clone()])).await?)
                .await?
        {
            put_item(world, &env, &text("TERMINAL_CWD"), workspace.clone()).await?;
        }
        if world
            .is_true(&world.get(&task, "branch_name").await?)
            .await?
        {
            put_item(
                world,
                &env,
                &text("HERMES_KANBAN_BRANCH"),
                world.get(&task, "branch_name").await?,
            )
            .await?;
        }
        if !world.get(&task, "current_run_id").await?.is_none() {
            put_item(
                world,
                &env,
                &text("HERMES_KANBAN_RUN_ID"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&task, "current_run_id").await?]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_true(&world.get(&task, "claim_lock").await?)
            .await?
        {
            put_item(
                world,
                &env,
                &text("HERMES_KANBAN_CLAIM_LOCK"),
                world.get(&task, "claim_lock").await?,
            )
            .await?;
        }
        if world.is_true(&world.get(&task, "goal_mode").await?).await? {
            put_item(world, &env, &text("HERMES_KANBAN_GOAL_MODE"), text("1")).await?;
            if !world.get(&task, "goal_max_turns").await?.is_none() {
                put_item(
                    world,
                    &env,
                    &text("HERMES_KANBAN_GOAL_MAX_TURNS"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([call(
                            world,
                            "builtins:int",
                            Args::new([world.get(&task, "goal_max_turns").await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        let mut each_10 = Each::of(
            world,
            &Val::tuple([
                text("TERMINAL_TIMEOUT"),
                text("TERMINAL_MAX_FOREGROUND_TIMEOUT"),
            ]),
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let var = thing_11;
            let override_ = call(
                world,
                "hermes_cli.kanban_db_dispatch:_worker_terminal_timeout_env",
                Args::new([
                    world.get(&task, "max_runtime_seconds").await?,
                    world.call(&env, "get", Args::new([var.clone()])).await?,
                ]),
            )
            .await?;
            if !override_.is_none() {
                put_item(world, &env, &var, override_.clone()).await?;
            }
        }
        put_item(
            world,
            &env,
            &text("HERMES_KANBAN_DB"),
            call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "kanban_db_path",
                        Args::default().with("board", board.clone()),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        put_item(
            world,
            &env,
            &text("HERMES_KANBAN_WORKSPACES_ROOT"),
            call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "workspaces_root",
                        Args::default().with("board", board.clone()),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        put_item(world, &env, &text("HERMES_KANBAN_BOARD"), {
            let first_12 = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                    "_normalize_board_slug",
                    Args::new([board.clone()]),
                )
                .await?;
            if world.is_true(&first_12).await? {
                first_12
            } else {
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "get_current_board",
                        Args::default(),
                    )
                    .await?
            }
        })
        .await?;
        put_item(world, &env, &text("HERMES_PROFILE"), profile_arg.clone()).await?;
        let delegated_child_env_marker = world
            .look_up("agent.delegation_context:DELEGATED_CHILD_ENV_MARKER")
            .await?;
        world
            .call(
                &env,
                "pop",
                Args::new([delegated_child_env_marker.clone(), Val::None]),
            )
            .await?;
        world
            .call(&env, "pop", Args::new([text("HERMES_TUI"), Val::None]))
            .await?;
        let mut cmd = call(
            world,
            "hermes_cli.kanban_db_dispatch:_worker_argv",
            Args::new([
                task.clone(),
                profile_arg.clone(),
                world
                    .call(&env, "get", Args::new([text("HERMES_HOME")]))
                    .await?,
            ]),
        )
        .await?;
        let anchor_pythonpath = world
            .look_up("cron.scheduler_worker_env:anchor_pythonpath")
            .await?;
        let pin_hermes_tree_on_pythonpath = world
            .look_up("cron.scheduler_worker_env:pin_hermes_tree_on_pythonpath")
            .await?;
        env = world
            .call(
                &anchor_pythonpath,
                "__call__",
                Args::new([world
                    .call(
                        &pin_hermes_tree_on_pythonpath,
                        "__call__",
                        Args::new([
                            env.clone(),
                            call(
                                world,
                                "hermes_cli.kanban_db_dispatch:Path",
                                Args::new([call(
                                    world,
                                    "hermes_cli.kanban_db_dispatch:project_root_str",
                                    Args::default(),
                                )
                                .await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
            )
            .await?;
        cmd = call(
            world,
            "hermes_cli.kanban_db_dispatch:_restart_safe_worker_argv",
            Args::new([task.clone(), cmd.clone()]),
        )
        .await?;
        let systemd_user_bus_env = world
            .look_up("gateway.systemd_scope:systemd_user_bus_env")
            .await?;
        env = world
            .call(&systemd_user_bus_env, "__call__", Args::new([env.clone()]))
            .await?;
        let log_f = call(
            world,
            "hermes_cli.kanban_db_dispatch:_open_worker_log",
            Args::new([task.clone(), board.clone()]),
        )
        .await?;
        let mut proc = Val::None;
        let mut done_13 = block(async {
            proc = call(
                world,
                "subprocess:Popen",
                Args::new([cmd.clone()])
                    .with(
                        "cwd",
                        if world
                            .is_true(
                                &call(world, "posixpath:isdir", Args::new([workspace.clone()]))
                                    .await?,
                            )
                            .await?
                        {
                            workspace.clone()
                        } else {
                            Val::None
                        },
                    )
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("stdout", log_f.clone())
                    .with("stderr", world.look_up("subprocess:STDOUT").await?)
                    .with("env", env.clone())
                    .with("start_new_session", Val::Bool(true))
                    .with(
                        "creationflags",
                        if world
                            .is_true(
                                &world
                                    .get(
                                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                                        "_IS_WINDOWS",
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            world
                                .get(&world.look_up("subprocess").await?, "CREATE_NO_WINDOW")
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
        if let Err(error_14) = &done_13 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:FileNotFoundError")?).await? {
                done_13 = block(async {
world.call(&log_f, "close", Args::default()).await?;
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("`hermes` executable not found on PATH. Install Hermes Agent or activate its venv before running the kanban dispatcher.")])).await?).await);
}).await;
            }
        }
        match done_13? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &world
                    .get(
                        &world.look_up("hermes_cli.kanban_db_dispatch:_kb").await?,
                        "_IS_WINDOWS",
                    )
                    .await?,
            )
            .await?
        {
            let new_15 = proc.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.kanban_db_dispatch:_live_worker_procs")
                    .await?,
                &world.get(&proc, "pid").await?,
                new_15,
            )
            .await?;
        }
        world.get(&proc, "pid").await
    })
}

/// `hermes_cli.kanban_db_dispatch:run_daemon`
fn run_daemon(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let interval = locals.take("interval");
        let max_spawn = locals.take("max_spawn");
        let failure_limit = locals.take("failure_limit");
        let stop_event = locals.shared("stop_event");
        let on_tick = locals.take("on_tick");
        let threading = world.look_up("threading").await?;
        if stop_event.get().is_none() {
            stop_event.set(world.call(&threading, "Event", Args::default()).await?);
        }
        let handle = world.closure(
            "hermes_cli.kanban_db_dispatch:run_daemon.<locals>._handle",
            &[],
            run_daemon_handle,
            vec![
                Param {
                    name: "_signum",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "_frame",
                    kind: "",
                    default: None,
                },
            ],
            &[("stop_event", &stop_event)],
        );
        if is_same(
            &world
                .call(&threading, "current_thread", Args::default())
                .await?,
            &world
                .call(&threading, "main_thread", Args::default())
                .await?,
        ) {
            let mut each_1 =
                Each::of(world, &Val::tuple([text("SIGINT"), text("SIGTERM")])).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let sig_name = thing_2;
                let sig = call(
                    world,
                    "builtins:getattr",
                    Args::new([world.look_up("signal").await?, sig_name.clone(), Val::None]),
                )
                .await?;
                if !sig.is_none() {
                    let scope_3 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([
                            world.name("builtins:ValueError")?,
                            world.name("builtins:OSError")?,
                        ]),
                    )
                    .await?;
                    enter(world, &scope_3).await?;
                    let done_4 = block(async {
                        call(
                            world,
                            "signal:signal",
                            Args::new([sig.clone(), handle.clone()]),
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
            }
        }
        let mut caps = Val::None;
        let mut conn = Val::None;
        let mut res = Val::None;
        let mut traceback = Val::None;
        while !(world
            .is_true(
                &world
                    .call(&stop_event.get(), "is_set", Args::default())
                    .await?,
            )
            .await?)
        {
            let mut done_5 = block(async {
                caps = call(
                    world,
                    "hermes_cli.kanban_db_dispatch:resolve_dispatch_caps",
                    Args::new([max_spawn.clone()]),
                )
                .await?;
                let scope_6 = call(
                    world,
                    "contextlib:closing",
                    Args::new([world
                        .call(
                            &world.look_up("hermes_cli.kanban_db_dispatch:_kbc").await?,
                            "connect",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
                let entered_8 = enter(world, &scope_6).await?;
                let done_7 = block(async {
                    conn = entered_8;
                    res = call(
                        world,
                        "hermes_cli.kanban_db_dispatch:dispatch_once",
                        Args::new([conn.clone()])
                            .with("failure_limit", failure_limit.clone())
                            .all_named(&caps, world)
                            .await?,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                if !on_tick.is_none() {
                    let scope_9 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_9).await?;
                    let done_10 = block(async {
                        world
                            .call(&on_tick, "__call__", Args::new([res.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_9, done_10).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_5 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        traceback = world.look_up("traceback").await?;
                        world.call(&traceback, "print_exc", Args::default()).await?;
                        Ok(Flow::Next)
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
            world
                .call(
                    &stop_event.get(),
                    "wait",
                    Args::default().with("timeout", interval.clone()),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_dispatch:run_daemon.<locals>._handle`
fn run_daemon_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stop_event = locals.shared("stop_event");
        world
            .call(&stop_event.get(), "set", Args::default())
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_db_dispatch:describe_suppression",
        describe_suppression
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_wait_status_from_returncode",
        wait_status_from_returncode
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_record_worker_exit",
        record_worker_exit
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_classify_worker_exit",
        classify_worker_exit
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_exit_code_kind",
        exit_code_kind
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_worker_log_exit_code",
        worker_log_exit_code
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:reap_worker_zombies",
        reap_worker_zombies
    ),
    code!("hermes_cli.kanban_db_dispatch:_pid_alive", pid_alive),
    code!(
        "hermes_cli.kanban_db_dispatch:_process_fingerprint",
        process_fingerprint
    ),
    code!("hermes_cli.kanban_db_dispatch:_worker_alive", worker_alive),
    code!("hermes_cli.kanban_db_dispatch:_pid_recycled", pid_recycled),
    code!("hermes_cli.kanban_db_dispatch:_kill_fn", kill_fn),
    code!(
        "hermes_cli.kanban_db_dispatch:_poll_worker_exit",
        poll_worker_exit
    ),
    code!("hermes_cli.kanban_db_dispatch:_sigkill", sigkill),
    code!(
        "hermes_cli.kanban_db_dispatch:_terminate_reclaimed_worker",
        terminate_reclaimed_worker
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:reap_terminal_workers",
        reap_terminal_workers
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_reap_terminal_worker_row",
        reap_terminal_worker_row
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_worker_survived_termination",
        worker_survived_termination
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_defer_reclaim_for_live_worker",
        defer_reclaim_for_live_worker
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:heartbeat_worker",
        heartbeat_worker
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:enforce_max_runtime",
        enforce_max_runtime
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:detect_stale_running",
        detect_stale_running
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:reconcile_orphaned_running",
        reconcile_orphaned_running
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_error_fingerprint",
        error_fingerprint
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_protocol_violation_streak",
        protocol_violation_streak
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_exit_summary_marker",
        exit_summary_marker
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_log_noise_prefixes",
        log_noise_prefixes
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_worker_final_output",
        worker_final_output
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_DeadWorker.run_outcome",
        dead_worker_run_outcome
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_classify_dead_worker",
        classify_dead_worker
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_classify_dead_worker_exit",
        classify_dead_worker_exit
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_reclaim_dead_workers",
        reclaim_dead_workers
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_account_crashes",
        account_crashes
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:detect_crashed_workers",
        detect_crashed_workers
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_record_task_failure",
        record_task_failure
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_set_worker_pid",
        set_worker_pid
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:adopt_worker_pid",
        adopt_worker_pid
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_clear_failure_counter",
        clear_failure_counter
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_profile_exists_fn",
        profile_exists_fn
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_dispatch_profile_allowlist",
        dispatch_profile_allowlist
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:dispatch_profile_allowlist_summary",
        dispatch_profile_allowlist_summary
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_has_spawnable",
        has_spawnable
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:has_spawnable_ready",
        has_spawnable_ready
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:has_spawnable_review",
        has_spawnable_review
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:review_dispatch_enabled",
        review_dispatch_enabled
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_system_memory_sample",
        system_memory_sample
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:derive_default_max_in_progress",
        derive_default_max_in_progress
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:resolve_max_in_progress",
        resolve_max_in_progress
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_kanban_config",
        kanban_config
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:resolve_dispatch_caps",
        resolve_dispatch_caps
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:count_running_tasks",
        count_running_tasks
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:count_running_tasks_other_boards",
        count_running_tasks_other_boards
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_memory_pressure_level",
        memory_pressure_level
    ),
    code!("hermes_cli.kanban_db_dispatch:dispatch_once", dispatch_once),
    code!(
        "hermes_cli.kanban_db_dispatch:_dispatch_lane_task",
        dispatch_lane_task
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_run_reclaim_phase",
        run_reclaim_phase
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_tick_spawn_budget",
        tick_spawn_budget
    ),
    code!("hermes_cli.kanban_db_dispatch:_lane_rows", lane_rows),
    code!(
        "hermes_cli.kanban_db_dispatch:_any_spawnable_review",
        any_spawnable_review
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_resolve_default_assignee",
        resolve_default_assignee
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_dispatch_once_locked",
        dispatch_once_locked
    ),
    code!("hermes_cli.kanban_db_dispatch:_positive_int", positive_int),
    code!(
        "hermes_cli.kanban_db_dispatch:_module_hermes_argv",
        module_hermes_argv
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_absolute_hermes_path",
        absolute_hermes_path
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_looks_like_path",
        looks_like_path
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_is_windows_batch_shim",
        is_windows_batch_shim
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_path_search_names",
        path_search_names
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_safe_which_no_cwd",
        safe_which_no_cwd
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_hermes_path_argv",
        hermes_path_argv
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_resolve_hermes_argv",
        resolve_hermes_argv
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_worker_terminal_timeout_env",
        worker_terminal_timeout_env
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_worker_profile_scope",
        worker_profile_scope
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_resolve_worker_cli_toolsets",
        resolve_worker_cli_toolsets
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_retag_legacy_worker_sessions",
        retag_legacy_worker_sessions
    ),
    code!("hermes_cli.kanban_db_dispatch:_worker_argv", worker_argv),
    code!(
        "hermes_cli.kanban_db_dispatch:_restart_safe_worker_argv",
        restart_safe_worker_argv
    ),
    code!(
        "hermes_cli.kanban_db_dispatch:_default_spawn",
        default_spawn
    ),
    code!("hermes_cli.kanban_db_dispatch:run_daemon", run_daemon),
];
