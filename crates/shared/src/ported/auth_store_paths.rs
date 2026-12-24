//! `hermes_cli.auth_store_paths` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.auth_store_paths:_resolved_key`
fn resolved_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &path,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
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
                    return Ok(Flow::Return(
                        call(world, "builtins:str", Args::new([path.clone()])).await?,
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

/// `hermes_cli.auth_store_paths:same_dir`
fn same_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        let mut a = Val::None;
        let mut b = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    call(world, "os:stat", Args::new([left.clone()])).await?,
                    call(world, "os:stat", Args::new([right.clone()])).await?,
                ]),
            )
            .await?;
            a = part_2;
            b = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(
                        equal(
                            world,
                            &call(
                                world,
                                "hermes_cli.auth_store_paths:_resolved_key",
                                Args::new([left.clone()]),
                            )
                            .await?,
                            &call(
                                world,
                                "hermes_cli.auth_store_paths:_resolved_key",
                                Args::new([right.clone()]),
                            )
                            .await?,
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
        if !(world.is_true(&world.get(&a, "st_ino").await?).await?
            && world.is_true(&world.get(&b, "st_ino").await?).await?)
        {
            return Ok(Val::Bool(
                equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.auth_store_paths:_resolved_key",
                        Args::new([left.clone()]),
                    )
                    .await?,
                    &call(
                        world,
                        "hermes_cli.auth_store_paths:_resolved_key",
                        Args::new([right.clone()]),
                    )
                    .await?,
                )
                .await?,
            ));
        }
        call(
            world,
            "posixpath:samestat",
            Args::new([a.clone(), b.clone()]),
        )
        .await
    })
}

/// `hermes_cli.auth_store_paths:store_lock_path`
fn store_lock_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_path = locals.take("auth_path");
        let append_suffix = locals.shared("append_suffix");
        let to_lock = world.closure(
            "hermes_cli.auth_store_paths:store_lock_path.<locals>._to_lock",
            &[],
            store_lock_path_to_lock,
            vec![Param {
                name: "path",
                kind: "",
                default: None,
            }],
            &[("append_suffix", &append_suffix)],
        );
        let link_lock = world
            .call(&to_lock, "__call__", Args::new([auth_path.clone()]))
            .await?;
        let shared = if world
            .is_true(
                &world
                    .call(&auth_path, "is_symlink", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &to_lock,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_cli.auth_store_paths:Path",
                        Args::new([call(
                            world,
                            "posixpath:realpath",
                            Args::new([auth_path.clone()]),
                        )
                        .await?]),
                    )
                    .await?]),
                )
                .await?
        } else {
            link_lock.clone()
        };
        if (equal(world, &shared, &link_lock).await?)
            || world
                .is_true(&world.call(&shared, "exists", Args::default()).await?)
                .await?
            || world
                .is_true(
                    &call(
                        world,
                        "os:access",
                        Args::new([
                            world.get(&shared, "parent").await?,
                            world.look_up("os:W_OK").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(shared.clone());
        }
        Ok(link_lock.clone())
    })
}

/// `hermes_cli.auth_store_paths:store_lock_path.<locals>._to_lock`
fn store_lock_path_to_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let append_suffix = locals.shared("append_suffix");
        Ok(if world.is_true(&append_suffix.get()).await? {
            world
                .call(
                    &path,
                    "with_name",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world.get(&path, "name").await?,
                        &text(".lock"),
                    )
                    .await?]),
                )
                .await?
        } else {
            world
                .call(&path, "with_suffix", Args::new([text(".lock")]))
                .await?
        })
    })
}

/// `hermes_cli.auth_store_paths:open_lock_file`
fn open_lock_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_path = locals.take("lock_path");
        let mode = locals.take("mode");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &lock_path,
                        "open",
                        Args::new([mode.clone()]).with("encoding", text("utf-8")),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:PermissionError")?).await? {
                done_1 = block(async {
                    if !(world
                        .is_true(&world.call(&lock_path, "exists", Args::default()).await?)
                        .await?)
                    {
                        return Err(error_2.clone());
                    }
                    return Ok(Flow::Return(
                        world
                            .call(
                                &lock_path,
                                "open",
                                Args::new([text("r")]).with("encoding", text("utf-8-sig")),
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

pub(super) static NAMES: Names = &[
    code!("hermes_cli.auth_store_paths:_resolved_key", resolved_key),
    code!("hermes_cli.auth_store_paths:same_dir", same_dir),
    code!(
        "hermes_cli.auth_store_paths:store_lock_path",
        store_lock_path
    ),
    code!("hermes_cli.auth_store_paths:open_lock_file", open_lock_file),
];
