//! `hermes_cli.install_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.install_identity:_install_id_file_lock`
fn install_id_file_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let fd = call(
            world,
            "os:open",
            Args::new([
                op(world, Op::Div, &root, &text(".install_id.lock")).await?,
                op(
                    world,
                    Op::Or,
                    &world.look_up("os:O_RDWR").await?,
                    &world.look_up("os:O_CREAT").await?,
                )
                .await?,
                Val::Int(384),
            ]),
        )
        .await?;
        let windows = Val::Bool(equal(world, &world.look_up("os:name").await?, &text("nt")).await?);
        let mut msvcrt = Val::None;
        let mut fcntl = Val::None;
        let done_1 = block(async {
            if world.is_true(&windows).await? {
                msvcrt = world.look_up("msvcrt").await?;
                if equal(
                    world,
                    &world
                        .get(
                            &call(world, "os:fstat", Args::new([fd.clone()])).await?,
                            "st_size",
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?
                {
                    call(
                        world,
                        "os:write",
                        Args::new([fd.clone(), Val::from(vec![0])]),
                    )
                    .await?;
                    call(world, "os:fsync", Args::new([fd.clone()])).await?;
                }
                call(
                    world,
                    "os:lseek",
                    Args::new([fd.clone(), Val::Int(0), world.look_up("os:SEEK_SET").await?]),
                )
                .await?;
                world
                    .call(
                        &msvcrt,
                        "locking",
                        Args::new([
                            fd.clone(),
                            world.get(&msvcrt, "LK_LOCK").await?,
                            Val::Int(1),
                        ]),
                    )
                    .await?;
            } else {
                fcntl = world.look_up("fcntl").await?;
                world
                    .call(
                        &fcntl,
                        "flock",
                        Args::new([fd.clone(), world.get(&fcntl, "LOCK_EX").await?]),
                    )
                    .await?;
            }
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            let done_3 = block(async {
                if world.is_true(&windows).await? {
                    call(
                        world,
                        "os:lseek",
                        Args::new([fd.clone(), Val::Int(0), world.look_up("os:SEEK_SET").await?]),
                    )
                    .await?;
                    world
                        .call(
                            &msvcrt,
                            "locking",
                            Args::new([
                                fd.clone(),
                                world.get(&msvcrt, "LK_UNLCK").await?,
                                Val::Int(1),
                            ]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &fcntl,
                            "flock",
                            Args::new([fd.clone(), world.get(&fcntl, "LOCK_UN").await?]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            let end_4 = block(async {
                call(world, "os:close", Args::new([fd.clone()])).await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_4 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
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

/// `hermes_cli.install_identity:_read_existing`
fn read_existing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut existing = Val::None;
        let mut done_1 = block(async {
            existing = world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &path,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::None, Val::Bool(true)])));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:UnicodeDecodeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::None, Val::Bool(false)])));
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
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.install_identity:_INSTALL_ID_RE")
                                .await?,
                            "fullmatch",
                            Args::new([existing.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                Val::tuple([existing.clone(), Val::Bool(false)])
            } else {
                Val::tuple([Val::None, Val::Bool(true)])
            },
        )
    })
}

/// `hermes_cli.install_identity:read_or_create_install_id`
fn read_or_create_install_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut root = locals.take("root");
        root = if root.is_none() {
            call(
                world,
                "hermes_cli.install_identity:get_default_hermes_root",
                Args::default(),
            )
            .await?
        } else {
            root.clone()
        };
        let path = op(
            world,
            Op::Div,
            &root,
            &world
                .look_up("hermes_cli.install_identity:_INSTALL_ID_FILENAME")
                .await?,
        )
        .await?;
        let scope_1 = world
            .look_up("hermes_cli.install_identity:_INSTALL_ID_PUBLICATION_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.install_identity:_read_existing",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?;
            let mut existing = part_3;
            let _unused = part_4;
            if !existing.is_none() {
                return Ok(Flow::Return(existing.clone()));
            }
            let mut done_5 = block(async {
                let mkdir_under_hermes_home = world
                    .look_up("hermes_constants:mkdir_under_hermes_home")
                    .await?;
                world
                    .call(
                        &mkdir_under_hermes_home,
                        "__call__",
                        Args::new([root.clone()]),
                    )
                    .await?;
                let scope_6 = call(
                    world,
                    "hermes_cli.install_identity:_install_id_file_lock",
                    Args::new([root.clone()]),
                )
                .await?;
                enter(world, &scope_6).await?;
                let done_7 = block(async {
                    let [part_8, part_9] = unpack(
                        world,
                        &call(
                            world,
                            "hermes_cli.install_identity:_read_existing",
                            Args::new([path.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    existing = part_8;
                    let mint = part_9;
                    if !world.is_true(&mint).await? {
                        return Ok(Flow::Return(existing.clone()));
                    }
                    call(
                        world,
                        "hermes_cli.install_identity:atomic_write_text",
                        Args::new([
                            path.clone(),
                            op(
                                world,
                                Op::Add,
                                &world
                                    .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                                    .await?,
                                &text("\n"),
                            )
                            .await?,
                        ])
                        .with("tmp_prefix", text(".install_id-"))
                        .with("fsync_dir", Val::Bool(true))
                        .with("mode", Val::Int(384)),
                    )
                    .await?;
                    let committed = world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &path,
                                            "read_text",
                                            Args::default().with("encoding", text("utf-8-sig")),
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
                    return Ok(Flow::Return(
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &world
                                            .look_up("hermes_cli.install_identity:_INSTALL_ID_RE")
                                            .await?,
                                        "fullmatch",
                                        Args::new([committed.clone()]),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            committed.clone()
                        } else {
                            Val::None
                        },
                    ));
                })
                .await;
                match leave(world, &scope_6, done_7).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_5 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_5? {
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

/// `hermes_cli.install_identity:get_install_id`
fn get_install_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cache = locals.take("cache");
        let root = call(
            world,
            "hermes_cli.install_identity:get_default_hermes_root",
            Args::default(),
        )
        .await?;
        let root_key = Shared::of(call(world, "builtins:str", Args::new([root.clone()])).await?);
        let target_cache = Shared::of(if cache.is_none() {
            world
                .look_up("hermes_cli.install_identity:_INSTALL_ID_CACHE")
                .await?
        } else {
            cache.clone()
        });
        let cached = world.closure(
            "hermes_cli.install_identity:get_install_id.<locals>._cached",
            &[],
            get_install_id_cached,
            vec![],
            &[("root_key", &root_key), ("target_cache", &target_cache)],
        );
        let mut value = Val::None;
        if world
            .is_true(&{
                value = world.call(&cached, "__call__", Args::default()).await?;
                value.clone()
            })
            .await?
        {
            return Ok(value.clone());
        }
        let scope_1 = world
            .look_up("hermes_cli.install_identity:_INSTALL_ID_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&{
                    value = world.call(&cached, "__call__", Args::default()).await?;
                    value.clone()
                })
                .await?
            {
                return Ok(Flow::Return(value.clone()));
            }
            value = call(
                world,
                "hermes_cli.install_identity:read_or_create_install_id",
                Args::new([root.clone()]),
            )
            .await?;
            if world.is_true(&value).await? {
                let new_3 = root_key.get();
                put_item(world, &target_cache.get(), &text("root"), new_3).await?;
                let new_4 = value.clone();
                put_item(world, &target_cache.get(), &text("value"), new_4).await?;
            }
            return Ok(Flow::Return(value.clone()));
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

/// `hermes_cli.install_identity:get_install_id.<locals>._cached`
fn get_install_id_cached(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root_key = locals.shared("root_key");
        let target_cache = locals.shared("target_cache");
        let cached = world
            .call(&target_cache.get(), "get", Args::new([text("value")]))
            .await?;
        Ok(
            if world.is_true(&cached).await?
                && (contains(
                    world,
                    &Val::tuple([Val::None, root_key.get()]),
                    &world
                        .call(&target_cache.get(), "get", Args::new([text("root")]))
                        .await?,
                )
                .await?)
            {
                cached.clone()
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.install_identity:_install_id_file_lock",
        install_id_file_lock
    ),
    code!("hermes_cli.install_identity:_read_existing", read_existing),
    code!(
        "hermes_cli.install_identity:read_or_create_install_id",
        read_or_create_install_id
    ),
    code!("hermes_cli.install_identity:get_install_id", get_install_id),
];
