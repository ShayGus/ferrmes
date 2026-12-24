//! `storage_space` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `storage_space:no_space_at`
fn no_space_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "tempfile:NamedTemporaryFile",
                Args::default()
                    .with("prefix", text(".space-probe-"))
                    .with("dir", directory.clone())
                    .with("buffering", Val::Int(0)),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let probe = entered_4;
                world
                    .call(
                        &probe,
                        "write",
                        Args::new(
                            [op(world, Op::Mul, &Val::from(vec![0]), &Val::Int(4096)).await?],
                        ),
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(
                        contains(
                            world,
                            &world.look_up("storage_space:NO_SPACE_ERRNOS").await?,
                            &world.get(&exc, "errno").await?,
                        )
                        .await?,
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
        Ok(Val::Bool(false))
    })
}

/// `storage_space:_reserve`
fn reserve(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &call(
                world,
                "storage_space:get_default_hermes_root",
                Args::default(),
            )
            .await?,
            &world.look_up("storage_space:DISK_RESERVE_NAME").await?,
        )
        .await
    })
}

/// `storage_space:release_reserve`
fn release_reserve(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            world
                .call(
                    &call(world, "storage_space:_reserve", Args::default()).await?,
                    "unlink",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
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
        Ok(Val::Bool(true))
    })
}

/// `storage_space:release_reserve_if_full`
fn release_reserve_if_full(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = call(world, "storage_space:_reserve", Args::default()).await?;
        Ok({
            let first_2 = world.call(&path, "exists", Args::default()).await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "storage_space:no_space_at",
                        Args::new([world.get(&path, "parent").await?]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        call(world, "storage_space:release_reserve", Args::default()).await?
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

/// `storage_space:ensure_reserve`
fn ensure_reserve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let megabytes = locals.take("megabytes");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "storage_space:_reserve", Args::default()).await?,
                op(world, Op::Left, &megabytes, &Val::Int(20)).await?,
            ]),
        )
        .await?;
        let path = part_1;
        let size = part_2;
        if equal(
            world,
            &if world
                .is_true(&world.call(&path, "exists", Args::default()).await?)
                .await?
            {
                world
                    .get(
                        &world.call(&path, "stat", Args::default()).await?,
                        "st_size",
                    )
                    .await?
            } else {
                Val::Int(0)
            },
            &size,
        )
        .await?
        {
            return Ok(Val::None);
        }
        call(world, "storage_space:release_reserve", Args::default()).await?;
        let mut done_3 = block(async {
            if !world.is_true(&size).await?
                || (ordered(
                    world,
                    &world
                        .get(
                            &call(
                                world,
                                "shutil:disk_usage",
                                Args::new([world.get(&path, "parent").await?]),
                            )
                            .await?,
                            "free",
                        )
                        .await?,
                    &op(
                        world,
                        Op::Mul,
                        &size,
                        &world.look_up("storage_space:_ARM_HEADROOM").await?,
                    )
                    .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let scope_4 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("wb")]),
            )
            .await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let reserve = entered_6;
                world
                    .call(
                        &reserve,
                        "writelines",
                        Args::new([list({
                            let mut all_7 = Vec::new();
                            let mut each_8 = Each::of(
                                world,
                                &call(world, "builtins:range", Args::new([megabytes.clone()]))
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_9) = each_8.next(world).await? {
                                let _unused = thing_9;
                                all_7.push(
                                    call(
                                        world,
                                        "os:urandom",
                                        Args::new([op(
                                            world,
                                            Op::Left,
                                            &Val::Int(1),
                                            &Val::Int(20),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                );
                            }
                            all_7
                        })]),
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
        if let Err(error_10) = &done_3 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    call(world, "storage_space:release_reserve", Args::default()).await?;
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
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("storage_space:no_space_at", no_space_at),
    code!("storage_space:_reserve", reserve),
    code!("storage_space:release_reserve", release_reserve),
    code!(
        "storage_space:release_reserve_if_full",
        release_reserve_if_full
    ),
    code!("storage_space:ensure_reserve", ensure_reserve),
];
