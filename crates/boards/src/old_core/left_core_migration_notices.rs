//! `hermes_cli.left_core_migration.notices` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.left_core_migration.notices:defer_startup_notice`
fn defer_startup_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let log = locals.take("log");
        let home = locals.take("home");
        if world.is_true(&log).await? {
            world
                .call(
                    &world
                        .look_up("hermes_cli.left_core_migration.notices:logger")
                        .await?,
                    "warning",
                    Args::new([message.clone()]),
                )
                .await?;
        }
        call(
            world,
            "hermes_cli.left_core_migration.notices:keep_startup_notice",
            Args::new([message.clone()]).with("home", home.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.notices:keep_startup_notice`
fn keep_startup_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let mut home = locals.take("home");
        if home.is_none() {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            home = call(
                world,
                "hermes_cli.left_core_migration.notices:Path",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.left_core_migration.notices:_queue_notice",
            Args::new([
                call(
                    world,
                    "hermes_cli.left_core_migration.notices:Path",
                    Args::new([home.clone()]),
                )
                .await?,
                message.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.notices:_notice_file`
fn notice_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        op(
            world,
            Op::Div,
            &op(world, Op::Div, &home, &text("cache")).await?,
            &text("left-core-notices.jsonl"),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.notices:_notices_locked`
fn notices_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let threading = world.look_up("threading").await?;
        let file_lock = world.look_up("hermes_cli.auth:_file_lock").await?;
        let path = call(
            world,
            "hermes_cli.left_core_migration.notices:_notice_file",
            Args::new([home.clone()]),
        )
        .await?;
        let scope_1 = world
            .call(
                &file_lock,
                "__call__",
                Args::new([
                    world
                        .call(
                            &path,
                            "with_name",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3 += &shown(world, &world.get(&path, "name").await?, ' ', "")
                                    .await?;
                                shown_3.push_str(".lock");
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                    world.call(&threading, "local", Args::default()).await?,
                    Val::Float(5.0),
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("Timed out waiting for the left-core notice lock (");
                        shown_4 += &shown(world, &path, ' ', "").await?;
                        shown_4.push_str(")");
                        Val::from(shown_4)
                    },
                ]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            locals.give(path.clone()).await?;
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

/// `hermes_cli.left_core_migration.notices:_queue_notice`
fn queue_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let message = locals.take("message");
        let json = world.look_up("json").await?;
        let line = world
            .call(&json, "dumps", Args::new([message.clone()]))
            .await?;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "hermes_cli.left_core_migration.notices:_notices_locked",
                Args::new([home.clone()]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let path = entered_4;
                if world
                    .is_true(&world.call(&path, "exists", Args::default()).await?)
                    .await?
                    && (contains(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &path,
                                        "read_text",
                                        Args::default().with("encoding", text("utf-8-sig")),
                                    )
                                    .await?,
                                "splitlines",
                                Args::default(),
                            )
                            .await?,
                        &line,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                let scope_5 = call(
                    world,
                    "builtins:open",
                    Args::new([path.clone(), text("a")]).with("encoding", text("utf-8")),
                )
                .await?;
                let entered_7 = enter(world, &scope_5).await?;
                let done_6 = block(async {
                    let fh = entered_7;
                    world
                        .call(
                            &fh,
                            "write",
                            Args::new([op(world, Op::Add, &line, &text("\n")).await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_5, done_6).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_8.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.left_core_migration.notices:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("left-core notice not kept for %s: %s"),
                                home.clone(),
                                exc.clone(),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.notices:_claim_notices`
fn claim_notices(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let json = world.look_up("json").await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.notices:_notice_file",
                            Args::new([home.clone()]),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let mut lines = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "hermes_cli.left_core_migration.notices:_notices_locked",
                Args::new([home.clone()]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let path = entered_4;
                lines = world
                    .call(
                        &world
                            .call(
                                &path,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?;
                world.call(&path, "unlink", Args::default()).await?;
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
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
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
        let messages = list(vec![]);
        let mut each_6 = Each::of(
            world,
            &world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([lines.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let line = thing_7;
            let mut done_8 = block(async {
                world
                    .call(
                        &messages,
                        "append",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&json, "loads", Args::new([line.clone()]))
                                .await?]),
                        )
                        .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:ValueError")?).await? {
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
        Ok(messages.clone())
    })
}

/// `hermes_cli.left_core_migration.notices:claim_kept_notices`
fn claim_kept_notices(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        call(
            world,
            "hermes_cli.left_core_migration.notices:_claim_notices",
            Args::new([call(
                world,
                "hermes_cli.left_core_migration.notices:Path",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.left_core_migration.notices:defer_startup_notice",
        defer_startup_notice
    ),
    code!(
        "hermes_cli.left_core_migration.notices:keep_startup_notice",
        keep_startup_notice
    ),
    code!(
        "hermes_cli.left_core_migration.notices:_notice_file",
        notice_file
    ),
    code!(
        "hermes_cli.left_core_migration.notices:_notices_locked",
        notices_locked
    ),
    code!(
        "hermes_cli.left_core_migration.notices:_queue_notice",
        queue_notice
    ),
    code!(
        "hermes_cli.left_core_migration.notices:_claim_notices",
        claim_notices
    ),
    code!(
        "hermes_cli.left_core_migration.notices:claim_kept_notices",
        claim_kept_notices
    ),
];
