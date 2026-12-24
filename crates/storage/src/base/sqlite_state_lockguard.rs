//! `persistence.sqlite._state.lockguard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.lockguard:supported`
fn supported(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            !&world
                .look_up("persistence.sqlite._state.lockguard:_F_OFD_SETLK")
                .await?
                .is_none(),
        ))
    })
}

/// `persistence.sqlite._state.lockguard:_flock`
fn flock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_type = locals.take("lock_type");
        let start = locals.take("start");
        let length = locals.take("length");
        if equal(
            world,
            &world
                .look_up("persistence.sqlite._state.lockguard:_FLOCK_FORMAT")
                .await?,
            &text("@qqihh"),
        )
        .await?
        {
            return call(
                world,
                "struct:pack",
                Args::new([
                    world
                        .look_up("persistence.sqlite._state.lockguard:_FLOCK_FORMAT")
                        .await?,
                    start.clone(),
                    length.clone(),
                    Val::Int(0),
                    lock_type.clone(),
                    world
                        .look_up("persistence.sqlite._state.lockguard:_SEEK_SET")
                        .await?,
                ]),
            )
            .await;
        }
        call(
            world,
            "struct:pack",
            Args::new([
                world
                    .look_up("persistence.sqlite._state.lockguard:_FLOCK_FORMAT")
                    .await?,
                lock_type.clone(),
                world
                    .look_up("persistence.sqlite._state.lockguard:_SEEK_SET")
                    .await?,
                start.clone(),
                length.clone(),
                Val::Int(0),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite._state.lockguard:_ofd_lock`
fn ofd_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        let lock_type = locals.take("lock_type");
        let start = locals.take("start");
        let length = locals.take("length");
        let cmd = locals.take("cmd");
        if !((!&world.look_up("fcntl").await?.is_none())
            && (!&world
                .look_up("persistence.sqlite._state.lockguard:_F_OFD_SETLK")
                .await?
                .is_none()))
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let mut done_1 = block(async {
            call(
                world,
                "fcntl:fcntl",
                Args::new([
                    fd.clone(),
                    if cmd.is_none() {
                        world
                            .look_up("persistence.sqlite._state.lockguard:_F_OFD_SETLK")
                            .await?
                    } else {
                        cmd.clone()
                    },
                    call(
                        world,
                        "persistence.sqlite._state.lockguard:_flock",
                        Args::new([lock_type.clone(), start.clone(), length.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BlockingIOError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._state.lockguard:_identity`
fn identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(world, "os:stat", Args::new([path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            world.get(&st, "st_dev").await?,
            world.get(&st, "st_ino").await?,
        ]))
    })
}

/// `persistence.sqlite._state.lockguard:own_descriptors`
fn own_descriptors(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut names = Val::None;
        let mut name = Val::None;
        let mut fd = Val::None;
        let mut st = Val::None;
        let mut each_1 =
            Each::of(world, &Val::tuple([text("/proc/self/fd"), text("/dev/fd")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let fd_dir = thing_2;
            let mut done_3 = block(async {
                names = call(world, "os:listdir", Args::new([fd_dir.clone()])).await?;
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
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            let found = list(vec![]);
            let mut each_5 = Each::of(world, &names).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                name = thing_6;
                if !(world
                    .is_true(&world.call(&name, "isdigit", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                fd = call(world, "builtins:int", Args::new([name.clone()])).await?;
                let mut done_7 = block(async {
                    st = call(world, "os:fstat", Args::new([fd.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_7 {
                    let error_8 = error_8.clone();
                    if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                        done_7 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_7? {
                    Flow::Continue => continue,
                    Flow::Next | Flow::Return(_) | Flow::Break => {}
                }
                world
                    .call(
                        &found,
                        "append",
                        Args::new([Val::tuple([
                            fd.clone(),
                            Val::tuple([
                                world.get(&st, "st_dev").await?,
                                world.get(&st, "st_ino").await?,
                            ]),
                        ])]),
                    )
                    .await?;
            }
            return Ok(found.clone());
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.lockguard:_own_fds_for`
fn own_fds_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identities = locals.take("identities");
        let mut each_1 = Each::of(world, &{
            let first_5 = call(
                world,
                "persistence.sqlite._state.lockguard:own_descriptors",
                Args::default(),
            )
            .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let fd = part_3;
            let ident = part_4;
            if contains(world, &identities, &ident).await? {
                locals.give(Val::tuple([fd.clone(), ident.clone()])).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.lockguard:_guard_ranges`
fn guard_ranges(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let base = call(world, "os:fspath", Args::new([db_path.clone()])).await?;
        let ranges = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    base.clone(),
                    Val::tuple([
                        world
                            .look_up("persistence.sqlite._state.lockguard:_SHARED_FIRST")
                            .await?,
                        world
                            .look_up("persistence.sqlite._state.lockguard:_SHARED_SIZE")
                            .await?,
                    ]),
                ]),
                Val::tuple([
                    op(world, Op::Add, &base, &text("-shm")).await?,
                    Val::tuple([
                        world
                            .look_up("persistence.sqlite._state.lockguard:_SHM_DMS_BYTE")
                            .await?,
                        Val::Int(1),
                    ]),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let path = part_3;
            let rng = part_4;
            let ident = call(
                world,
                "persistence.sqlite._state.lockguard:_identity",
                Args::new([path.clone()]),
            )
            .await?;
            if !ident.is_none() {
                put_item(world, &ranges, &ident, rng.clone()).await?;
            }
        }
        Ok(ranges.clone())
    })
}

/// `persistence.sqlite._state.lockguard:hold`
fn hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let mut held = locals.take("held");
        held = if held.is_none() {
            NewDict::default().done()
        } else {
            held.clone()
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.lockguard:supported",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Ok(held.clone());
        }
        let ranges = call(
            world,
            "persistence.sqlite._state.lockguard:_guard_ranges",
            Args::new([db_path.clone()]),
        )
        .await?;
        let mut done_1 = block(async {
            let scope_2 = world
                .look_up("persistence.sqlite._state.lockguard:_LOCK")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite._state.lockguard:_own_fds_for",
                        Args::new(
                            [call(world, "builtins:set", Args::new([ranges.clone()])).await?],
                        ),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let fd = part_6;
                    let ident = part_7;
                    let [part_8, part_9] =
                        unpack(world, &item(world, &ranges, &ident).await?).await?;
                    let start = part_8;
                    let length = part_9;
                    if world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite._state.lockguard:_ofd_lock",
                                Args::new([
                                    fd.clone(),
                                    world
                                        .look_up("persistence.sqlite._state.lockguard:_F_RDLCK")
                                        .await?,
                                    start.clone(),
                                    length.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?
                        && (!contains(world, &held, &ident).await?)
                    {
                        put_item(world, &held, &ident, item(world, &ranges, &ident).await?).await?;
                        let new_10 = op(
                            world,
                            Op::Add,
                            &world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite._state.lockguard:_HANDLES")
                                        .await?,
                                    "get",
                                    Args::new([ident.clone(), Val::Int(0)]),
                                )
                                .await?,
                            &Val::Int(1),
                        )
                        .await?;
                        put_item(
                            world,
                            &world
                                .look_up("persistence.sqlite._state.lockguard:_HANDLES")
                                .await?,
                            &ident,
                            new_10,
                        )
                        .await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_1 {
            let error_11 = error_11.clone();
            if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.lockguard:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("WAL lock guard unavailable for %s"),
                                call(world, "os:fspath", Args::new([db_path.clone()])).await?,
                            ])
                            .with("exc_info", error_11.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(held.clone())
    })
}

/// `persistence.sqlite._state.lockguard:release`
fn release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let held = locals.take("held");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.lockguard:supported",
                    Args::default(),
                )
                .await?,
            )
            .await?)
            || !world.is_true(&held).await?
        {
            return Ok(Val::None);
        }
        let scope_1 = world
            .look_up("persistence.sqlite._state.lockguard:_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let to_unlock = NewDict::default().done();
            let mut ident = Val::None;
            let mut each_3 =
                Each::of(world, &world.call(&held, "items", Args::default()).await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                ident = part_5;
                let rng = part_6;
                let remaining = op(
                    world,
                    Op::Sub,
                    &world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.lockguard:_HANDLES")
                                .await?,
                            "get",
                            Args::new([ident.clone(), Val::Int(1)]),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                    let new_7 = remaining.clone();
                    put_item(
                        world,
                        &world
                            .look_up("persistence.sqlite._state.lockguard:_HANDLES")
                            .await?,
                        &ident,
                        new_7,
                    )
                    .await?;
                } else {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.lockguard:_HANDLES")
                                .await?,
                            "pop",
                            Args::new([ident.clone(), Val::None]),
                        )
                        .await?;
                    put_item(world, &to_unlock, &ident, rng.clone()).await?;
                }
            }
            world.call(&held, "clear", Args::default()).await?;
            if !world.is_true(&to_unlock).await? {
                return Ok(Flow::Return(Val::None));
            }
            let mut done_8 = block(async {
                let mut each_9 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite._state.lockguard:_own_fds_for",
                        Args::new([
                            call(world, "builtins:set", Args::new([to_unlock.clone()])).await?
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    let fd = part_11;
                    ident = part_12;
                    let [part_13, part_14] =
                        unpack(world, &item(world, &to_unlock, &ident).await?).await?;
                    let start = part_13;
                    let length = part_14;
                    call(
                        world,
                        "persistence.sqlite._state.lockguard:_ofd_lock",
                        Args::new([
                            fd.clone(),
                            world
                                .look_up("persistence.sqlite._state.lockguard:_F_RDLCK")
                                .await?,
                            start.clone(),
                            length.clone(),
                        ])
                        .with(
                            "cmd",
                            world
                                .look_up("persistence.sqlite._state.lockguard:_F_SETLK")
                                .await?,
                        ),
                    )
                    .await?;
                    call(
                        world,
                        "persistence.sqlite._state.lockguard:_ofd_lock",
                        Args::new([
                            fd.clone(),
                            world
                                .look_up("persistence.sqlite._state.lockguard:_F_UNLCK")
                                .await?,
                            start.clone(),
                            length.clone(),
                        ]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_8 {
                let error_15 = error_15.clone();
                if takes(world, &error_15, &world.name("builtins:OSError")?).await? {
                    done_8 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_8?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite._state.lockguard:supported", supported),
    code!("persistence.sqlite._state.lockguard:_flock", flock),
    code!("persistence.sqlite._state.lockguard:_ofd_lock", ofd_lock),
    code!("persistence.sqlite._state.lockguard:_identity", identity),
    code!(
        "persistence.sqlite._state.lockguard:own_descriptors",
        own_descriptors
    ),
    code!(
        "persistence.sqlite._state.lockguard:_own_fds_for",
        own_fds_for
    ),
    code!(
        "persistence.sqlite._state.lockguard:_guard_ranges",
        guard_ranges
    ),
    code!("persistence.sqlite._state.lockguard:hold", hold),
    code!("persistence.sqlite._state.lockguard:release", release),
];
