//! `hermes_cli.runtime_state` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.runtime_state:lease_generation`
fn lease_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environment = locals.take("environment");
        call(
            world,
            "hermes_cli.runtime_state:lease_directory",
            Args::new([world.get(&environment, "parent").await?]),
        )
        .await
    })
}

/// `hermes_cli.runtime_state:lease_dirs`
fn lease_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.take("generation");
        let old = op(world, Op::Div, &generation, &text(".leases")).await?;
        let parent = world.get(&generation, "parent").await?;
        if equal(
            world,
            &world.get(&parent, "name").await?,
            &text("environments"),
        )
        .await?
        {
            return Ok(list(vec![
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Div,
                            &world.get(&parent, "parent").await?,
                            &text("leases"),
                        )
                        .await?,
                        &text("environments"),
                    )
                    .await?,
                    &world.get(&generation, "name").await?,
                )
                .await?,
                old.clone(),
            ]));
        }
        if (equal(
            world,
            &world.get(&parent, "name").await?,
            &text("generations"),
        )
        .await?)
            && (equal(
                world,
                &world.get(&parent, "parent.name").await?,
                &text("pm-runtime"),
            )
            .await?)
        {
            return Ok(list(vec![
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Div,
                            &world.get(&parent, "parent.parent").await?,
                            &text("leases"),
                        )
                        .await?,
                        &text("pm-runtime"),
                    )
                    .await?,
                    &world.get(&generation, "name").await?,
                )
                .await?,
                old.clone(),
            ]));
        }
        Ok(list(vec![old.clone()]))
    })
}

/// `hermes_cli.runtime_state:_make_lease_dirs`
fn make_lease_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let leases = locals.take("leases");
        if (equal(world, &world.get(&leases, "name").await?, &text(".leases")).await?)
            || (!equal(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.look_up("os").await?,
                                text("geteuid"),
                                world.closure(
                                    "hermes_cli.runtime_state:_make_lease_dirs.<locals>.<lambda>",
                                    &[],
                                    make_lease_dirs_lambda,
                                    vec![],
                                    &[],
                                ),
                            ]),
                        )
                        .await?,
                        "__call__",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?)
        {
            world
                .call(
                    &leases,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            return Ok(Val::None);
        }
        let state = item(world, &world.get(&leases, "parents").await?, &Val::Int(2)).await?;
        let scope_1 = call(world, "hermes_cli.runtime_state:ExitStack", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let stack = entered_3;
            let flags = op(
                world,
                Op::Or,
                &op(
                    world,
                    Op::Or,
                    &world.look_up("os:O_RDONLY").await?,
                    &world.look_up("os:O_DIRECTORY").await?,
                )
                .await?,
                &world.look_up("os:O_NOFOLLOW").await?,
            )
            .await?;
            let mut parent = call(
                world,
                "os:open",
                Args::new([
                    state.clone(),
                    op(
                        world,
                        Op::And,
                        &flags,
                        &inverted(&world.look_up("os:O_NOFOLLOW").await?)?,
                    )
                    .await?,
                ]),
            )
            .await?;
            world
                .call(
                    &stack,
                    "callback",
                    Args::new([world.look_up("os:close").await?, parent.clone()]),
                )
                .await?;
            let owner = call(world, "os:fstat", Args::new([parent.clone()])).await?;
            if equal(world, &world.get(&owner, "st_uid").await?, &Val::Int(0)).await? {
                world
                    .call(
                        &leases,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let mut exc = Val::None;
            let mut each_4 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .call(&leases, "relative_to", Args::new([state.clone()]))
                            .await?,
                        "parts",
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let name = thing_5;
                let mut created = Val::Bool(true);
                let mut done_6 = block(async {
                    call(
                        world,
                        "os:mkdir",
                        Args::new([name.clone()]).with("dir_fd", parent.clone()),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.name("builtins:FileExistsError")?).await? {
                        done_6 = block(async {
                            created = Val::Bool(false);
                            Ok(Flow::Next)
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
                let child = call(
                    world,
                    "os:open",
                    Args::new([name.clone(), flags.clone()]).with("dir_fd", parent.clone()),
                )
                .await?;
                world
                    .call(
                        &stack,
                        "callback",
                        Args::new([world.look_up("os:close").await?, child.clone()]),
                    )
                    .await?;
                if world.is_true(&created).await? {
                    let mut done_8 = block(async {
                        call(
                            world,
                            "os:fchown",
                            Args::new([
                                child.clone(),
                                world.get(&owner, "st_uid").await?,
                                world.get(&owner, "st_gid").await?,
                            ]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_9) = &done_8 {
                        let error_9 = error_9.clone();
                        if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                            exc = Val::from(error_9.clone());
                            done_8 = block(async {
                                let scope_10 = call(
                                    world,
                                    "hermes_cli.runtime_state:suppress",
                                    Args::new([world.name("builtins:OSError")?]),
                                )
                                .await?;
                                enter(world, &scope_10).await?;
                                let done_11 = block(async {
                                    call(
                                        world,
                                        "os:rmdir",
                                        Args::new([name.clone()]).with("dir_fd", parent.clone()),
                                    )
                                    .await?;
                                    Ok(Flow::Next)
                                })
                                .await;
                                match leave(world, &scope_10, done_11).await? {
                                    Flow::Next => {}
                                    flow @ Flow::Return(_) => return Ok(flow),
                                    flow => return Ok(flow),
                                }
                                world
                                    .set(
                                        &exc,
                                        "filename",
                                        call(world, "builtins:str", Args::new([leases.clone()]))
                                            .await?,
                                    )
                                    .await?;
                                return Err(error_9.clone());
                            })
                            .await;
                        }
                    }
                    match done_8? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                } else if equal(
                    world,
                    &world
                        .get(
                            &call(world, "os:fstat", Args::new([child.clone()])).await?,
                            "st_uid",
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?
                {
                    let scope_12 = call(
                        world,
                        "hermes_cli.runtime_state:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_12).await?;
                    let done_13 = block(async {
                        call(
                            world,
                            "os:fchown",
                            Args::new([
                                child.clone(),
                                world.get(&owner, "st_uid").await?,
                                world.get(&owner, "st_gid").await?,
                            ]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_12, done_13).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                }
                parent = child.clone();
            }
            return Ok(Flow::Return(Val::tuple([
                world.get(&owner, "st_uid").await?,
                world.get(&owner, "st_gid").await?,
            ])));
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

/// `hermes_cli.runtime_state:_make_lease_dirs.<locals>.<lambda>`
fn make_lease_dirs_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Int(1)) })
}

/// `hermes_cli.runtime_state:lease_directory`
fn lease_directory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.shared("generation");
        if !(world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &generation.get(), &text(".lease-managed")).await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(world.closure(
                "hermes_cli.runtime_state:lease_directory.<locals>.<lambda>",
                &[],
                lease_directory_lambda,
                vec![],
                &[],
            ));
        }
        let leases = item(
            world,
            &call(
                world,
                "hermes_cli.runtime_state:lease_dirs",
                Args::new([generation.get()]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?;
        let owner = call(
            world,
            "hermes_cli.runtime_state:_make_lease_dirs",
            Args::new([leases.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.runtime_state:_prune_unlocked_leases",
            Args::new([leases.clone()]),
        )
        .await?;
        let lease = Shared::of(Val::None);
        let fd = Shared::of(Val::None);
        let mut exc = Val::None;
        loop {
            lease.set(
                op(
                    world,
                    Op::Div,
                    &leases,
                    &world
                        .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                        .await?,
                )
                .await?,
            );
            fd.set(
                call(
                    world,
                    "os:open",
                    Args::new([
                        lease.get(),
                        op(
                            world,
                            Op::Or,
                            &op(
                                world,
                                Op::Or,
                                &world.look_up("os:O_CREAT").await?,
                                &world.look_up("os:O_EXCL").await?,
                            )
                            .await?,
                            &world.look_up("os:O_RDWR").await?,
                        )
                        .await?,
                        Val::Int(384),
                    ]),
                )
                .await?,
            );
            let mut done_1 = block(async {
                call(
                    world,
                    "hermes_cli.runtime_state:_lock",
                    Args::new([fd.get()]).with("wait", Val::Bool(true)),
                )
                .await?;
                if !owner.is_none() {
                    let mut done_2 = block(async {
                        call(
                            world,
                            "os:fchown",
                            Args::new([fd.get()]).all(&owner, world).await?,
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_3) = &done_2 {
                        let error_3 = error_3.clone();
                        if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                            exc = Val::from(error_3.clone());
                            done_2 = block(async {
                                let scope_4 = call(
                                    world,
                                    "hermes_cli.runtime_state:suppress",
                                    Args::new([world.name("builtins:OSError")?]),
                                )
                                .await?;
                                enter(world, &scope_4).await?;
                                let done_5 = block(async {
                                    world.call(&lease.get(), "unlink", Args::default()).await?;
                                    Ok(Flow::Next)
                                })
                                .await;
                                match leave(world, &scope_4, done_5).await? {
                                    Flow::Next => {}
                                    flow @ Flow::Return(_) => return Ok(flow),
                                    flow => return Ok(flow),
                                }
                                world
                                    .set(
                                        &exc,
                                        "filename",
                                        call(world, "builtins:str", Args::new([lease.get()]))
                                            .await?,
                                    )
                                    .await?;
                                return Err(error_3.clone());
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
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_1 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                    done_1 = block(async {
                        call(world, "os:close", Args::new([fd.get()])).await?;
                        return Err(error_6.clone());
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world
                .is_true(&world.call(&lease.get(), "exists", Args::default()).await?)
                .await?
            {
                break;
            }
            call(world, "os:close", Args::new([fd.get()])).await?;
        }
        let new_7 = op(
            world,
            Op::Add,
            &world
                .call(
                    &world.look_up("hermes_cli.runtime_state:_HELD").await?,
                    "get",
                    Args::new([generation.get(), Val::Int(0)]),
                )
                .await?,
            &Val::Int(1),
        )
        .await?;
        put_item(
            world,
            &world.look_up("hermes_cli.runtime_state:_HELD").await?,
            &generation.get(),
            new_7,
        )
        .await?;
        let release = Shared::of(Val::None);
        release.set(world.closure(
            "hermes_cli.runtime_state:lease_directory.<locals>.release",
            &[],
            lease_directory_release,
            vec![],
            &[
                ("fd", &fd),
                ("generation", &generation),
                ("lease", &lease),
                ("release", &release),
            ],
        ));
        call(world, "atexit:register", Args::new([release.get()])).await?;
        Ok(release.get())
    })
}

/// `hermes_cli.runtime_state:lease_directory.<locals>.<lambda>`
fn lease_directory_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.runtime_state:lease_directory.<locals>.release`
fn lease_directory_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.shared("fd");
        let generation = locals.shared("generation");
        let lease = locals.shared("lease");
        let release = locals.shared("release");
        call(world, "atexit:unregister", Args::new([release.get()])).await?;
        call(world, "os:close", Args::new([fd.get()])).await?;
        if ordered(
            world,
            &world
                .call(
                    &world.look_up("hermes_cli.runtime_state:_HELD").await?,
                    "get",
                    Args::new([generation.get(), Val::Int(0)]),
                )
                .await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let own_1 = world.look_up("hermes_cli.runtime_state:_HELD").await?;
            let index_2 = generation.get();
            let new = change(
                world,
                Op::Sub,
                &item(world, &own_1, &index_2).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_1, &index_2, new).await?;
        } else {
            world
                .call(
                    &world.look_up("hermes_cli.runtime_state:_HELD").await?,
                    "pop",
                    Args::new([generation.get(), Val::None]),
                )
                .await?;
        }
        let scope_3 = call(
            world,
            "hermes_cli.runtime_state:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            world.call(&lease.get(), "unlink", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:held_generations`
fn held_generations(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:list",
            Args::new([world.look_up("hermes_cli.runtime_state:_HELD").await?]),
        )
        .await
    })
}

/// `hermes_cli.runtime_state:_open_lease_probe`
fn open_lease_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease = locals.take("lease");
        if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return call(
                world,
                "os:open",
                Args::new([lease.clone(), world.look_up("os:O_RDWR").await?]),
            )
            .await;
        }
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let msvcrt = world.look_up("msvcrt").await?;
        let kernel32 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let new_1 = list(vec![
            world.get(&wintypes, "LPCWSTR").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "HANDLE").await?,
        ]);
        world
            .set(
                &world.get(&kernel32, "CreateFileW").await?,
                "argtypes",
                new_1,
            )
            .await?;
        let new_2 = world.get(&wintypes, "HANDLE").await?;
        world
            .set(
                &world.get(&kernel32, "CreateFileW").await?,
                "restype",
                new_2,
            )
            .await?;
        let new_3 = list(vec![world.get(&wintypes, "HANDLE").await?]);
        world
            .set(
                &world.get(&kernel32, "CloseHandle").await?,
                "argtypes",
                new_3,
            )
            .await?;
        let new_4 = world.get(&wintypes, "BOOL").await?;
        world
            .set(
                &world.get(&kernel32, "CloseHandle").await?,
                "restype",
                new_4,
            )
            .await?;
        let handle = world
            .call(
                &kernel32,
                "CreateFileW",
                Args::new([
                    call(world, "builtins:str", Args::new([lease.clone()])).await?,
                    Val::Int(3_221_225_472),
                    Val::Int(7),
                    Val::None,
                    Val::Int(3),
                    Val::Int(128),
                    Val::None,
                ]),
            )
            .await?;
        if equal(
            world,
            &handle,
            &world
                .get(
                    &world
                        .call(&ctypes, "c_void_p", Args::new([Val::Int(-1)]))
                        .await?,
                    "value",
                )
                .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &ctypes,
                        "WinError",
                        Args::new([world
                            .call(&ctypes, "get_last_error", Args::default())
                            .await?]),
                    )
                    .await?,
            )
            .await);
        }
        let mut done_5 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &msvcrt,
                        "open_osfhandle",
                        Args::new([
                            handle.clone(),
                            op(
                                world,
                                Op::Or,
                                &op(
                                    world,
                                    Op::Or,
                                    &world.look_up("os:O_RDWR").await?,
                                    &world.get(&world.look_up("os").await?, "O_BINARY").await?,
                                )
                                .await?,
                                &world
                                    .get(&world.look_up("os").await?, "O_NOINHERIT")
                                    .await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                done_5 = block(async {
                    world
                        .call(&kernel32, "CloseHandle", Args::new([handle.clone()]))
                        .await?;
                    return Err(error_6.clone());
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:_prune_unlocked_leases`
fn prune_unlocked_leases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let leases = locals.take("leases");
        let mut held = Val::Bool(false);
        let mut fd = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&leases, "glob", Args::new([text("*")])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let lease = thing_2;
            let mut done_3 = block(async {
                fd = call(
                    world,
                    "hermes_cli.runtime_state:_open_lease_probe",
                    Args::new([lease.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        held = Val::Bool(true);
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
            let done_5 = block(async {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.runtime_state:_lock",
                            Args::new([fd.clone()]).with("wait", Val::Bool(false)),
                        )
                        .await?,
                    )
                    .await?)
                {
                    held = Val::Bool(true);
                } else {
                    let mut done_6 = block(async {
                        world.call(&lease, "unlink", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_7) = &done_6 {
                        let error_7 = error_7.clone();
                        if takes(world, &error_7, &world.name("builtins:FileNotFoundError")?)
                            .await?
                        {
                            done_6 = block(async { Ok(Flow::Next) }).await;
                        } else if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                            done_6 = block(async {
                                held = Val::Bool(true);
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_6? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            let end_8 = block(async {
                call(world, "os:close", Args::new([fd.clone()])).await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_8 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(held.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.runtime_state:lease_generation",
        lease_generation
    ),
    code!("hermes_cli.runtime_state:lease_dirs", lease_dirs),
    code!("hermes_cli.runtime_state:_make_lease_dirs", make_lease_dirs),
    code!("hermes_cli.runtime_state:lease_directory", lease_directory),
    code!(
        "hermes_cli.runtime_state:held_generations",
        held_generations
    ),
    code!(
        "hermes_cli.runtime_state:_open_lease_probe",
        open_lease_probe
    ),
    code!(
        "hermes_cli.runtime_state:_prune_unlocked_leases",
        prune_unlocked_leases
    ),
];
