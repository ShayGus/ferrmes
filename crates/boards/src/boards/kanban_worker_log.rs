//! `hermes_cli.kanban_worker_log` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_worker_log:worker_log_rotation_config`
fn worker_log_rotation_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut kanban_cfg = locals.take("kanban_cfg");
        if kanban_cfg.is_none() {
            let mut done_1 = block(async {
                let load_config = world.look_up("hermes_cli.config:load_config").await?;
                kanban_cfg = {
                    let first_2 = world
                        .call(
                            &world
                                .call(&load_config, "__call__", Args::default())
                                .await?,
                            "get",
                            Args::new([text("kanban")]),
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        NewDict::default().done()
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        kanban_cfg = NewDict::default().done();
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
        }
        kanban_cfg = {
            let first_4 = kanban_cfg.clone();
            if world.is_true(&first_4).await? {
                first_4
            } else {
                NewDict::default().done()
            }
        };
        let positive_int = world
            .look_up("hermes_cli.kanban_db_dispatch:_positive_int")
            .await?;
        let max_bytes = world
            .call(
                &positive_int,
                "__call__",
                Args::new([
                    world
                        .call(
                            &kanban_cfg,
                            "get",
                            Args::new([text("worker_log_rotate_bytes")]),
                        )
                        .await?,
                    world
                        .look_up("hermes_cli.kanban_worker_log:DEFAULT_LOG_ROTATE_BYTES")
                        .await?,
                ])
                .with("minimum", Val::Int(1)),
            )
            .await?;
        let backup_count = world
            .call(
                &positive_int,
                "__call__",
                Args::new([
                    world
                        .call(
                            &kanban_cfg,
                            "get",
                            Args::new([text("worker_log_backup_count")]),
                        )
                        .await?,
                    world
                        .look_up("hermes_cli.kanban_worker_log:DEFAULT_LOG_BACKUP_COUNT")
                        .await?,
                ])
                .with("minimum", Val::Int(0)),
            )
            .await?;
        Ok(Val::tuple([max_bytes.clone(), backup_count.clone()]))
    })
}

/// `hermes_cli.kanban_worker_log:_rotated_log_path`
fn rotated_log_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_path = locals.take("log_path");
        let generation = locals.take("generation");
        world
            .call(
                &log_path,
                "with_suffix",
                Args::new([
                    op(world, Op::Add, &world.get(&log_path, "suffix").await?, &{
                        let mut shown_1 = String::new();
                        shown_1.push_str(".");
                        shown_1 += &shown(world, &generation, ' ', "").await?;
                        Val::from(shown_1)
                    })
                    .await?,
                ]),
            )
            .await
    })
}

/// `hermes_cli.kanban_worker_log:rotate_worker_log`
fn rotate_worker_log(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_path = locals.take("log_path");
        let max_bytes = locals.take("max_bytes");
        let mut backup_count = locals.take("backup_count");
        let mut done_1 = block(async {
            if !(world
                .is_true(&world.call(&log_path, "exists", Args::default()).await?)
                .await?)
                || (ordered(
                    world,
                    &world
                        .get(
                            &world.call(&log_path, "stat", Args::default()).await?,
                            "st_size",
                        )
                        .await?,
                    &max_bytes,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let positive_int = world
                .look_up("hermes_cli.kanban_db_dispatch:_positive_int")
                .await?;
            backup_count = world
                .call(
                    &positive_int,
                    "__call__",
                    Args::new([
                        backup_count.clone(),
                        world
                            .look_up("hermes_cli.kanban_worker_log:DEFAULT_LOG_BACKUP_COUNT")
                            .await?,
                    ])
                    .with("minimum", Val::Int(0)),
                )
                .await?;
            if equal(world, &backup_count, &Val::Int(0)).await? {
                world.call(&log_path, "unlink", Args::default()).await?;
                return Ok(Flow::Return(Val::None));
            }
            let oldest = call(
                world,
                "hermes_cli.kanban_worker_log:_rotated_log_path",
                Args::new([log_path.clone(), backup_count.clone()]),
            )
            .await?;
            let scope_2 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                if world
                    .is_true(&world.call(&oldest, "exists", Args::default()).await?)
                    .await?
                {
                    world.call(&oldest, "unlink", Args::default()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([
                        op(world, Op::Sub, &backup_count, &Val::Int(1)).await?,
                        Val::Int(0),
                        Val::Int(-1),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let generation = thing_5;
                let src = call(
                    world,
                    "hermes_cli.kanban_worker_log:_rotated_log_path",
                    Args::new([log_path.clone(), generation.clone()]),
                )
                .await?;
                if !(world
                    .is_true(&world.call(&src, "exists", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                let scope_6 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_6).await?;
                let done_7 = block(async {
                    world
                        .call(
                            &src,
                            "rename",
                            Args::new([call(
                                world,
                                "hermes_cli.kanban_worker_log:_rotated_log_path",
                                Args::new([
                                    log_path.clone(),
                                    op(world, Op::Add, &generation, &Val::Int(1)).await?,
                                ]),
                            )
                            .await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            let rotated = call(
                world,
                "hermes_cli.kanban_worker_log:_rotated_log_path",
                Args::new([log_path.clone(), Val::Int(1)]),
            )
            .await?;
            world
                .call(&log_path, "rename", Args::new([rotated.clone()]))
                .await?;
            world
                .call(
                    &rotated,
                    "chmod",
                    Args::new([op(
                        world,
                        Op::And,
                        &world
                            .get(
                                &world.call(&rotated, "stat", Args::default()).await?,
                                "st_mode",
                            )
                            .await?,
                        &Val::Int(4088),
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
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

/// `hermes_cli.kanban_worker_log:open_worker_log`
fn open_worker_log(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let log_path = locals.take("log_path");
        call(
            world,
            "hermes_cli.kanban_worker_log:rotate_worker_log",
            Args::new([log_path.clone()])
                .all(
                    &call(
                        world,
                        "hermes_cli.kanban_worker_log:worker_log_rotation_config",
                        Args::default(),
                    )
                    .await?,
                    world,
                )
                .await?,
        )
        .await?;
        let fd = call(
            world,
            "os:open",
            Args::new([
                log_path.clone(),
                op(
                    world,
                    Op::Or,
                    &op(
                        world,
                        Op::Or,
                        &op(
                            world,
                            Op::Or,
                            &world.look_up("os:O_WRONLY").await?,
                            &world.look_up("os:O_APPEND").await?,
                        )
                        .await?,
                        &world.look_up("os:O_CREAT").await?,
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([world.look_up("os").await?, text("O_BINARY"), Val::Int(0)]),
                    )
                    .await?,
                )
                .await?,
                Val::Int(432),
            ]),
        )
        .await?;
        let mut done_1 = block(async {
            let mode = world
                .get(
                    &call(world, "os:fstat", Args::new([fd.clone()])).await?,
                    "st_mode",
                )
                .await?;
            if world
                .is_true(&op(world, Op::And, &mode, &Val::Int(7)).await?)
                .await?
            {
                call(
                    world,
                    "os:chmod",
                    Args::new([
                        log_path.clone(),
                        op(world, Op::And, &mode, &Val::Int(4088)).await?,
                    ]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    call(world, "os:close", Args::new([fd.clone()])).await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "os:fdopen", Args::new([fd.clone(), text("ab")])).await
    })
}

/// `hermes_cli.kanban_worker_log:open_task_worker_log`
fn open_task_worker_log(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let board = locals.take("board");
        let kb = world.look_up("hermes_cli.kanban_db").await?;
        let log_path = world
            .call(
                &kb,
                "worker_log_path",
                Args::new([world.get(&task, "id").await?]).with("board", board.clone()),
            )
            .await?;
        world
            .call(
                &world.get(&log_path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        call(
            world,
            "hermes_cli.kanban_worker_log:open_worker_log",
            Args::new([log_path.clone()]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_worker_log:worker_log_rotation_config",
        worker_log_rotation_config
    ),
    code!(
        "hermes_cli.kanban_worker_log:_rotated_log_path",
        rotated_log_path
    ),
    code!(
        "hermes_cli.kanban_worker_log:rotate_worker_log",
        rotate_worker_log
    ),
    code!(
        "hermes_cli.kanban_worker_log:open_worker_log",
        open_worker_log
    ),
    code!(
        "hermes_cli.kanban_worker_log:open_task_worker_log",
        open_task_worker_log
    ),
];
