//! `pm.filesystem` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `pm.filesystem:is_junction`
fn is_junction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world
                        .get(
                            &world.call(&path, "lstat", Args::default()).await?,
                            "st_reparse_tag",
                        )
                        .await?,
                    &world
                        .get(&world.look_up("stat").await?, "IO_REPARSE_TAG_MOUNT_POINT")
                        .await?,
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
                    world.name("builtins:AttributeError")?,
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

/// `pm.filesystem:_long_form`
fn long_form(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        if world
            .is_true(
                &world
                    .call(
                        &text_,
                        "startswith",
                        Args::new([world.look_up("pm.filesystem:_VERBATIM").await?]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(text_.clone());
        }
        text_ = call(world, "ntpath:abspath", Args::new([text_.clone()])).await?;
        if world
            .is_true(
                &world
                    .call(&text_, "startswith", Args::new([text("\\\\")]))
                    .await?,
            )
            .await?
        {
            return op(
                world,
                Op::Add,
                &world.look_up("pm.filesystem:_VERBATIM_UNC").await?,
                &item(
                    world,
                    &text_,
                    &slice(world, Val::Int(2), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await;
        }
        op(
            world,
            Op::Add,
            &world.look_up("pm.filesystem:_VERBATIM").await?,
            &text_,
        )
        .await
    })
}

/// `pm.filesystem:long_root`
fn long_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok(
            if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                call(
                    world,
                    "pm.filesystem:Path",
                    Args::new([call(
                        world,
                        "pm.filesystem:_long_form",
                        Args::new([call(world, "os:fspath", Args::new([path.clone()])).await?]),
                    )
                    .await?]),
                )
                .await?
            } else {
                path.clone()
            },
        )
    })
}

/// `pm.filesystem:native`
fn native(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let text_ = call(world, "os:fspath", Args::new([path.clone()])).await?;
        if world
            .is_true(
                &world
                    .call(
                        &text_,
                        "startswith",
                        Args::new([world.look_up("pm.filesystem:_VERBATIM_UNC").await?]),
                    )
                    .await?,
            )
            .await?
        {
            return op(
                world,
                Op::Add,
                &text("\\\\"),
                &item(
                    world,
                    &text_,
                    &slice(
                        world,
                        call(
                            world,
                            "builtins:len",
                            Args::new([world.look_up("pm.filesystem:_VERBATIM_UNC").await?]),
                        )
                        .await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
            )
            .await;
        }
        world
            .call(
                &text_,
                "removeprefix",
                Args::new([world.look_up("pm.filesystem:_VERBATIM").await?]),
            )
            .await
    })
}

/// `pm.filesystem:lock_fd`
fn lock_fd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        let wait = locals.take("wait");
        let timeout = locals.take("timeout");
        let deadline = if timeout.is_none() {
            Val::None
        } else {
            op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &timeout,
            )
            .await?
        };
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            let msvcrt = world.look_up("msvcrt").await?;
            let mut exc = Val::None;
            loop {
                let mut done_1 = block(async {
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
                                world.get(&msvcrt, "LK_NBLCK").await?,
                                Val::Int(1),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                        exc = Val::from(error_2.clone());
                        done_1 = block(async {
                            if !contains(
                                world,
                                &Val::tuple([
                                    world.look_up("errno:EACCES").await?,
                                    world.look_up("errno:EAGAIN").await?,
                                    world.look_up("errno:EDEADLK").await?,
                                ]),
                                &world.get(&exc, "errno").await?,
                            )
                            .await?
                            {
                                return Err(error_2.clone());
                            }
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_1? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => continue,
                }
                if !world.is_true(&wait).await?
                    || (!deadline.is_none()
                        && (ordered(
                            world,
                            &call(world, "time:monotonic", Args::default()).await?,
                            &deadline,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?))
                {
                    return Ok(Val::Bool(false));
                }
                call(
                    world,
                    "time:sleep",
                    Args::new([world.look_up("pm.filesystem:_LOCK_POLL_SECONDS").await?]),
                )
                .await?;
            }
        } else {
            let fcntl = world.look_up("fcntl").await?;
            loop {
                let mut done_3 = block(async {
                    world
                        .call(
                            &fcntl,
                            "flock",
                            Args::new([
                                fd.clone(),
                                op(
                                    world,
                                    Op::Or,
                                    &world.get(&fcntl, "LOCK_EX").await?,
                                    &world.get(&fcntl, "LOCK_NB").await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
                if let Err(error_4) = &done_3 {
                    let error_4 = error_4.clone();
                    if takes(world, &error_4, &world.name("builtins:BlockingIOError")?).await? {
                        done_3 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_3? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => continue,
                }
                if !world.is_true(&wait).await?
                    || (!deadline.is_none()
                        && (ordered(
                            world,
                            &call(world, "time:monotonic", Args::default()).await?,
                            &deadline,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?))
                {
                    return Ok(Val::Bool(false));
                }
                call(
                    world,
                    "time:sleep",
                    Args::new([world.look_up("pm.filesystem:_LOCK_POLL_SECONDS").await?]),
                )
                .await?;
            }
        }
    })
}

/// `pm.filesystem:unlock_fd`
fn unlock_fd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        let scope_1 = call(
            world,
            "pm.filesystem:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                let msvcrt = world.look_up("msvcrt").await?;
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
                let fcntl = world.look_up("fcntl").await?;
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
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `pm.filesystem:lock_path`
fn lock_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let timeout = locals.take("timeout");
        let create_dir = locals.take("create_dir");
        let read_only = locals.take("read_only");
        let deadline = if timeout.is_none() {
            Val::None
        } else {
            op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &timeout,
            )
            .await?
        };
        let flags = if world.is_true(&read_only).await? {
            world.look_up("os:O_RDONLY").await?
        } else {
            op(
                world,
                Op::Or,
                &world.look_up("os:O_CREAT").await?,
                &world.look_up("os:O_RDWR").await?,
            )
            .await?
        };
        let mut fd = Val::None;
        let mut remaining = Val::None;
        loop {
            if world.is_true(&create_dir).await? {
                world
                    .call(
                        &world.get(&path, "parent").await?,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
            }
            let mut done_1 = block(async {
                fd = call(
                    world,
                    "os:open",
                    Args::new([path.clone(), flags.clone(), Val::Int(384)]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                    done_1 = block(async {
                        if !world.is_true(&create_dir).await?
                            || world
                                .is_true(
                                    &world
                                        .call(
                                            &world.get(&path, "parent").await?,
                                            "is_dir",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?
                        {
                            return Err(error_2.clone());
                        }
                        if !deadline.is_none()
                            && (ordered(
                                world,
                                &call(world, "time:monotonic", Args::default()).await?,
                                &deadline,
                                std::cmp::Ordering::is_ge,
                            )
                            .await?)
                        {
                            return Ok(Flow::Return(Val::None));
                        }
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            let mut done_3 = block(async {
                remaining = if deadline.is_none() {
                    Val::None
                } else {
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Float(0.0),
                            op(
                                world,
                                Op::Sub,
                                &deadline,
                                &call(world, "time:monotonic", Args::default()).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?
                };
                if !(world
                    .is_true(
                        &call(
                            world,
                            "pm.filesystem:lock_fd",
                            Args::new([fd.clone()])
                                .with("wait", Val::Bool(true))
                                .with("timeout", remaining.clone()),
                        )
                        .await?,
                    )
                    .await?)
                {
                    call(world, "os:close", Args::new([fd.clone()])).await?;
                    return Ok(Flow::Return(Val::None));
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "pm.filesystem:lock_matches_path",
                            Args::new([fd.clone(), path.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(fd.clone()));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:BaseException")?).await? {
                    done_3 = block(async {
                        call(world, "os:close", Args::new([fd.clone()])).await?;
                        return Err(error_4.clone());
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            call(world, "os:close", Args::new([fd.clone()])).await?;
            if !deadline.is_none()
                && (ordered(
                    world,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &deadline,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                return Ok(Val::None);
            }
        }
    })
}

/// `pm.filesystem:lock_matches_path`
fn lock_matches_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.take("fd");
        let path = locals.take("path");
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "posixpath:samestat",
                    Args::new([
                        call(world, "os:fstat", Args::new([fd.clone()])).await?,
                        call(world, "os:stat", Args::new([path.clone()])).await?,
                    ]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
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

/// `pm.filesystem:_lock_old_path`
fn lock_old_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let timeout = locals.take("timeout");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "pm.filesystem:lock_path",
                    Args::new([path.clone()])
                        .with("timeout", timeout.clone())
                        .with("create_dir", Val::Bool(true)),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if !contains(
                        world,
                        &world.look_up("pm.filesystem:_READ_ONLY_ERRNOS").await?,
                        &world.get(&exc, "errno").await?,
                    )
                    .await?
                    {
                        return Err(error_2.clone());
                    }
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
        let mut done_3 = block(async {
            call(
                world,
                "os:close",
                Args::new([call(
                    world,
                    "os:open",
                    Args::new([path.clone(), world.look_up("os:O_RDONLY").await?]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Int(-1)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_5 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "pm.filesystem:lock_path",
                    Args::new([path.clone()])
                        .with("timeout", timeout.clone())
                        .with("read_only", Val::Bool(true)),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:FileNotFoundError")?).await? {
                done_5 = block(async {
                    return Ok(Flow::Return(Val::Int(-1)));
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

/// `pm.filesystem:moved_lock`
fn moved_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.take("old");
        let new = locals.take("new");
        let timeout = locals.take("timeout");
        let deadline = if timeout.is_none() {
            Val::None
        } else {
            op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &timeout,
            )
            .await?
        };
        let held = list(vec![]);
        let mut fd = Val::None;
        let done_1 = block(async {
            fd = call(
                world,
                "pm.filesystem:_lock_old_path",
                Args::new([old.clone(), timeout.clone()]),
            )
            .await?;
            if !fd.is_none() {
                if ordered(world, &fd, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                    world.call(&held, "append", Args::new([fd.clone()])).await?;
                }
                let remaining = if deadline.is_none() {
                    Val::None
                } else {
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Float(0.0),
                            op(
                                world,
                                Op::Sub,
                                &deadline,
                                &call(world, "time:monotonic", Args::default()).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?
                };
                fd = call(
                    world,
                    "pm.filesystem:lock_path",
                    Args::new([new.clone()])
                        .with("timeout", remaining.clone())
                        .with("create_dir", Val::Bool(true)),
                )
                .await?;
                if !fd.is_none() {
                    world.call(&held, "append", Args::new([fd.clone()])).await?;
                } else {
                    while world.is_true(&held).await? {
                        call(
                            world,
                            "os:close",
                            Args::new([world.call(&held, "pop", Args::default()).await?]),
                        )
                        .await?;
                    }
                }
            }
            locals.give(Val::Bool(!fd.is_none())).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:reversed", Args::new([held.clone()])).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                fd = thing_4;
                call(world, "os:close", Args::new([fd.clone()])).await?;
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

/// `pm.filesystem:read_bytes_or_none`
fn read_bytes_or_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world.call(&path, "read_bytes", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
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

/// `pm.filesystem:file_digest`
fn file_digest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let data = call(
            world,
            "pm.filesystem:read_bytes_or_none",
            Args::new([path.clone()]),
        )
        .await?;
        Ok(if !data.is_none() {
            world
                .call(
                    &call(world, "hashlib:sha256", Args::new([data.clone()])).await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `pm.filesystem:durable_write_bytes`
fn durable_write_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let data = locals.take("data");
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "tempfile:mkstemp",
                Args::default()
                    .with("dir", world.get(&path, "parent").await?)
                    .with("prefix", text(".publish-")),
            )
            .await?,
        )
        .await?;
        let fd = part_1;
        let temporary = part_2;
        let done_3 = block(async {
            let scope_4 = call(world, "os:fdopen", Args::new([fd.clone(), text("wb")])).await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let stream = entered_6;
                world
                    .call(&stream, "write", Args::new([data.clone()]))
                    .await?;
                world.call(&stream, "flush", Args::default()).await?;
                call(
                    world,
                    "os:fsync",
                    Args::new([world.call(&stream, "fileno", Args::default()).await?]),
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
            call(
                world,
                "os:replace",
                Args::new([temporary.clone(), path.clone()]),
            )
            .await?;
            if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                let directory = call(
                    world,
                    "os:open",
                    Args::new([
                        world.get(&path, "parent").await?,
                        world.look_up("os:O_RDONLY").await?,
                    ]),
                )
                .await?;
                let done_7 = block(async {
                    call(world, "os:fsync", Args::new([directory.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                let end_8 = block(async {
                    call(world, "os:close", Args::new([directory.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await?;
                match end_8 {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                match done_7? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await;
        let end_9 = block(async {
            world
                .call(
                    &call(world, "pm.filesystem:Path", Args::new([temporary.clone()])).await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_9 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `pm.filesystem:inherit_parent_acl`
fn inherit_parent_acl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let staging = locals.take("staging");
        if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(Val::Bool(false));
        }
        let api = call(world, "pm.filesystem:_AclApi", Args::default()).await?;
        if !(world
            .is_true(
                &world
                    .call(&api, "set_dacl", Args::new([path.clone(), list(vec![])]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let user = world.call(&api, "token_user_sid", Args::default()).await?;
        let mask = if !user.is_none() {
            world
                .call(
                    &api,
                    "access_owed",
                    Args::new(
                        [call(world, "pm.filesystem:Path", Args::new([path.clone()])).await?],
                    )
                    .with("staging", staging.clone()),
                )
                .await?
        } else {
            Val::None
        };
        Ok(if world.is_true(&mask).await? {
            world
                .call(
                    &api,
                    "set_dacl",
                    Args::new([
                        path.clone(),
                        list(vec![
                            call(
                                world,
                                "pm.filesystem:_allow_ace",
                                Args::new([user.clone(), mask.clone()]),
                            )
                            .await?,
                        ]),
                    ]),
                )
                .await?
        } else {
            Val::Bool(true)
        })
    })
}

/// `pm.filesystem:_AclApi.__init__`
fn acl_api_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                ctypes.clone(),
                world.get(&wintypes, "HANDLE").await?,
                world.get(&wintypes, "DWORD").await?,
            ]),
        )
        .await?;
        world.set(&this, "ctypes", part_1).await?;
        let handle = part_2;
        let dword = part_3;
        let value_4 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("advapi32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        world.set(&this, "advapi", value_4.clone()).await?;
        let advapi = value_4.clone();
        let value_5 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        world.set(&this, "kernel32", value_5.clone()).await?;
        let kernel32 = value_5.clone();
        let new_6 = list(vec![
            world.get(&wintypes, "LPCWSTR").await?,
            world.get(&ctypes, "c_int").await?,
            dword.clone(),
            world.get(&ctypes, "c_void_p").await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&ctypes, "c_void_p").await?,
        ]);
        world
            .set(
                &world.get(&advapi, "SetNamedSecurityInfoW").await?,
                "argtypes",
                new_6,
            )
            .await?;
        let new_7 = dword.clone();
        world
            .set(
                &world.get(&advapi, "SetNamedSecurityInfoW").await?,
                "restype",
                new_7,
            )
            .await?;
        let new_8 = list(vec![
            handle.clone(),
            dword.clone(),
            world
                .call(&ctypes, "POINTER", Args::new([handle.clone()]))
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "OpenProcessToken").await?,
                "argtypes",
                new_8,
            )
            .await?;
        let new_9 = list(vec![
            handle.clone(),
            world.get(&ctypes, "c_int").await?,
            world.get(&ctypes, "c_void_p").await?,
            dword.clone(),
            world
                .call(&ctypes, "POINTER", Args::new([dword.clone()]))
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "GetTokenInformation").await?,
                "argtypes",
                new_9,
            )
            .await?;
        let new_10 = list(vec![world.get(&ctypes, "c_void_p").await?]);
        world
            .set(
                &world.get(&advapi, "GetLengthSid").await?,
                "argtypes",
                new_10,
            )
            .await?;
        let new_11 = list(vec![
            world.get(&wintypes, "LPCWSTR").await?,
            world
                .call(
                    &ctypes,
                    "POINTER",
                    Args::new([world.get(&ctypes, "c_void_p").await?]),
                )
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "ConvertStringSidToSidW").await?,
                "argtypes",
                new_11,
            )
            .await?;
        let new_12 = list(vec![
            handle.clone(),
            dword.clone(),
            dword.clone(),
            world.get(&ctypes, "c_void_p").await?,
            dword.clone(),
            world.get(&ctypes, "c_void_p").await?,
            dword.clone(),
            world.get(&ctypes, "c_void_p").await?,
            world
                .call(&ctypes, "POINTER", Args::new([handle.clone()]))
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "CreateRestrictedToken").await?,
                "argtypes",
                new_12,
            )
            .await?;
        let new_13 = list(vec![
            handle.clone(),
            world.get(&ctypes, "c_int").await?,
            world
                .call(&ctypes, "POINTER", Args::new([handle.clone()]))
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "DuplicateToken").await?,
                "argtypes",
                new_13,
            )
            .await?;
        let new_14 = list(vec![
            world.get(&wintypes, "LPCWSTR").await?,
            dword.clone(),
            world.get(&ctypes, "c_void_p").await?,
            dword.clone(),
            world
                .call(&ctypes, "POINTER", Args::new([dword.clone()]))
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "GetFileSecurityW").await?,
                "argtypes",
                new_14,
            )
            .await?;
        let new_15 = list(vec![
            world.get(&ctypes, "c_void_p").await?,
            handle.clone(),
            dword.clone(),
            world.get(&ctypes, "c_void_p").await?,
            world.get(&ctypes, "c_void_p").await?,
            world
                .call(&ctypes, "POINTER", Args::new([dword.clone()]))
                .await?,
            world
                .call(&ctypes, "POINTER", Args::new([dword.clone()]))
                .await?,
            world
                .call(
                    &ctypes,
                    "POINTER",
                    Args::new([world.get(&wintypes, "BOOL").await?]),
                )
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "AccessCheck").await?,
                "argtypes",
                new_15,
            )
            .await?;
        let new_16 = list(vec![
            world.get(&ctypes, "c_void_p").await?,
            world.get(&ctypes, "c_void_p").await?,
            world
                .call(
                    &ctypes,
                    "POINTER",
                    Args::new([world.get(&ctypes, "c_void_p").await?]),
                )
                .await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&wintypes, "BOOL").await?,
            world.get(&wintypes, "ULONG").await?,
            handle.clone(),
            world.get(&ctypes, "c_void_p").await?,
        ]);
        world
            .set(
                &world.get(&advapi, "CreatePrivateObjectSecurityEx").await?,
                "argtypes",
                new_16,
            )
            .await?;
        let new_17 = list(vec![
            world
                .call(
                    &ctypes,
                    "POINTER",
                    Args::new([world.get(&ctypes, "c_void_p").await?]),
                )
                .await?,
        ]);
        world
            .set(
                &world.get(&advapi, "DestroyPrivateObjectSecurity").await?,
                "argtypes",
                new_17,
            )
            .await?;
        let new_18 = handle.clone();
        world
            .set(
                &world.get(&kernel32, "GetCurrentProcess").await?,
                "restype",
                new_18,
            )
            .await?;
        let new_19 = list(vec![handle.clone()]);
        world
            .set(
                &world.get(&kernel32, "CloseHandle").await?,
                "argtypes",
                new_19,
            )
            .await?;
        let new_20 = list(vec![world.get(&ctypes, "c_void_p").await?]);
        world
            .set(
                &world.get(&kernel32, "LocalFree").await?,
                "argtypes",
                new_20,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `pm.filesystem:_AclApi.set_dacl`
fn acl_api_set_dacl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        let aces = locals.take("aces");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([Val::Int(1), Val::Int(4), Val::Int(536_870_912)]),
        )
        .await?;
        let se_file_object = part_1;
        let dacl = part_2;
        let unprotected_dacl = part_3;
        let acl = world
            .call(
                &world.get(&this, "ctypes").await?,
                "create_string_buffer",
                Args::new([
                    call(world, "pm.filesystem:_acl_bytes", Args::new([aces.clone()])).await?,
                ]),
            )
            .await?;
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &world.get(&this, "advapi").await?,
                        "SetNamedSecurityInfoW",
                        Args::new([
                            call(world, "os:fspath", Args::new([path.clone()])).await?,
                            se_file_object.clone(),
                            op(world, Op::Or, &dacl, &unprotected_dacl).await?,
                            Val::None,
                            Val::None,
                            acl.clone(),
                            Val::None,
                        ]),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?,
        ))
    })
}

/// `pm.filesystem:_AclApi._process_token`
fn acl_api_process_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let access = locals.take("access");
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let token = world.call(&wintypes, "HANDLE", Args::default()).await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "advapi").await?,
                        "OpenProcessToken",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "kernel32").await?,
                                    "GetCurrentProcess",
                                    Args::default(),
                                )
                                .await?,
                            access.clone(),
                            world
                                .call(
                                    &world.get(&this, "ctypes").await?,
                                    "byref",
                                    Args::new([token.clone()]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(token.clone())
    })
}

/// `pm.filesystem:_AclApi.token_user_sid`
fn acl_api_token_user_sid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let token = world
            .call(&this, "_process_token", Args::new([Val::Int(8)]))
            .await?;
        if token.is_none() {
            return Ok(Val::None);
        }
        let done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(
                            &world.get(&this, "ctypes").await?,
                            "create_string_buffer",
                            Args::new([Val::Int(256)]),
                        )
                        .await?,
                    world.call(&wintypes, "DWORD", Args::default()).await?,
                ]),
            )
            .await?;
            let buffer = part_2;
            let needed = part_3;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "advapi").await?,
                            "GetTokenInformation",
                            Args::new([
                                token.clone(),
                                Val::Int(1),
                                buffer.clone(),
                                Val::Int(256),
                                world
                                    .call(
                                        &world.get(&this, "ctypes").await?,
                                        "byref",
                                        Args::new([needed.clone()]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let sid = item(
                world,
                &world
                    .call(
                        &world.get(&this, "ctypes").await?,
                        "cast",
                        Args::new([
                            buffer.clone(),
                            world
                                .call(
                                    &world.get(&this, "ctypes").await?,
                                    "POINTER",
                                    Args::new([world.get(&this, "ctypes.c_void_p").await?]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "ctypes").await?,
                        "string_at",
                        Args::new([
                            sid.clone(),
                            world
                                .call(
                                    &world.get(&this, "advapi").await?,
                                    "GetLengthSid",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        let end_4 = block(async {
            world
                .call(
                    &world.get(&this, "kernel32").await?,
                    "CloseHandle",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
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

/// `pm.filesystem:_AclApi._descriptor`
fn acl_api_descriptor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world.get(&this, "ctypes").await?,
                op(
                    world,
                    Op::Or,
                    &op(world, Op::Or, &Val::Int(1), &Val::Int(2)).await?,
                    &Val::Int(4),
                )
                .await?,
                world.call(&wintypes, "DWORD", Args::default()).await?,
            ]),
        )
        .await?;
        let ctypes = part_1;
        let info = part_2;
        let needed = part_3;
        world
            .call(
                &world.get(&this, "advapi").await?,
                "GetFileSecurityW",
                Args::new([
                    call(world, "os:fspath", Args::new([path.clone()])).await?,
                    info.clone(),
                    Val::None,
                    Val::Int(0),
                    world
                        .call(&ctypes, "byref", Args::new([needed.clone()]))
                        .await?,
                ]),
            )
            .await?;
        let descriptor = world
            .call(
                &ctypes,
                "create_string_buffer",
                Args::new([call(
                    world,
                    "builtins:max",
                    Args::new([world.get(&needed, "value").await?, Val::Int(1)]),
                )
                .await?]),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "advapi").await?,
                        "GetFileSecurityW",
                        Args::new([
                            call(world, "os:fspath", Args::new([path.clone()])).await?,
                            info.clone(),
                            descriptor.clone(),
                            needed.clone(),
                            world
                                .call(&ctypes, "byref", Args::new([needed.clone()]))
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(descriptor.clone())
    })
}

/// `pm.filesystem:_AclApi._check`
fn acl_api_check(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let descriptor = locals.take("descriptor");
        let token = locals.take("token");
        let desired = locals.take("desired");
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let ctypes = world.get(&this, "ctypes").await?;
        let mapping = world
            .call(
                &op(
                    world,
                    Op::Mul,
                    &world.get(&wintypes, "DWORD").await?,
                    &Val::Int(4),
                )
                .await?,
                "__call__",
                Args::default()
                    .all(
                        &world.look_up("pm.filesystem:_FILE_GENERIC_MAPPING").await?,
                        world,
                    )
                    .await?,
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&ctypes, "create_string_buffer", Args::new([Val::Int(1024)]))
                    .await?,
                world
                    .call(&wintypes, "DWORD", Args::new([Val::Int(1024)]))
                    .await?,
            ]),
        )
        .await?;
        let privileges = part_1;
        let privileges_size = part_2;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world.call(&wintypes, "DWORD", Args::default()).await?,
                world.call(&wintypes, "BOOL", Args::default()).await?,
            ]),
        )
        .await?;
        let mask = part_3;
        let status = part_4;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "advapi").await?,
                        "AccessCheck",
                        Args::new([
                            descriptor.clone(),
                            token.clone(),
                            desired.clone(),
                            mapping.clone(),
                            privileges.clone(),
                            world
                                .call(&ctypes, "byref", Args::new([privileges_size.clone()]))
                                .await?,
                            world
                                .call(&ctypes, "byref", Args::new([mask.clone()]))
                                .await?,
                            world
                                .call(&ctypes, "byref", Args::new([status.clone()]))
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(
            if world.is_true(&world.get(&status, "value").await?).await? {
                world.get(&mask, "value").await?
            } else {
                Val::Int(0)
            },
        )
    })
}

/// `pm.filesystem:_AclApi._tree_usable`
fn acl_api_tree_usable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let root_descriptor = locals.take("root_descriptor");
        let creator = locals.take("creator");
        let standard = locals.take("standard");
        let staging = locals.take("staging");
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let ctypes = world.get(&this, "ctypes").await?;
        let mapping = world
            .call(
                &op(
                    world,
                    Op::Mul,
                    &world.get(&wintypes, "DWORD").await?,
                    &Val::Int(4),
                )
                .await?,
                "__call__",
                Args::default()
                    .all(
                        &world.look_up("pm.filesystem:_FILE_GENERIC_MAPPING").await?,
                        world,
                    )
                    .await?,
            )
            .await?;
        let flags = op(
            world,
            Op::Or,
            &op(world, Op::Or, &Val::Int(1), &Val::Int(8)).await?,
            &Val::Int(16),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.call(&ctypes, "c_void_p", Args::default()).await?,
                world.call(&ctypes, "c_void_p", Args::default()).await?,
            ]),
        )
        .await?;
        let folder = part_1;
        let file = part_2;
        let mut descriptor = Val::None;
        let done_3 = block(async {
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "advapi").await?,
                            "CreatePrivateObjectSecurityEx",
                            Args::new([
                                root_descriptor.clone(),
                                Val::None,
                                world
                                    .call(&ctypes, "byref", Args::new([folder.clone()]))
                                    .await?,
                                Val::None,
                                Val::Bool(true),
                                flags.clone(),
                                creator.clone(),
                                mapping.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "advapi").await?,
                            "CreatePrivateObjectSecurityEx",
                            Args::new([
                                folder.clone(),
                                Val::None,
                                world
                                    .call(&ctypes, "byref", Args::new([file.clone()]))
                                    .await?,
                                Val::None,
                                Val::Bool(false),
                                flags.clone(),
                                creator.clone(),
                                mapping.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let mut checks = list(vec![Val::tuple([
                file.clone(),
                standard.clone(),
                world.look_up("pm.filesystem:_FILE_READ_EXECUTE").await?,
            ])]);
            if world.is_true(&staging).await? {
                checks = change(
                    world,
                    Op::Add,
                    &checks,
                    &list(vec![
                        Val::tuple([
                            root_descriptor.clone(),
                            creator.clone(),
                            world.look_up("pm.filesystem:_FILE_ADD_ENTRIES").await?,
                        ]),
                        Val::tuple([
                            folder.clone(),
                            creator.clone(),
                            world.look_up("pm.filesystem:_FILE_ADD_ENTRIES").await?,
                        ]),
                    ]),
                )
                .await?;
            }
            let mut each_4 = Each::of(world, &checks).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
                descriptor = part_6;
                let token = part_7;
                let desired = part_8;
                let granted = world
                    .call(
                        &this,
                        "_check",
                        Args::new([descriptor.clone(), token.clone(), desired.clone()]),
                    )
                    .await?;
                if granted.is_none() {
                    return Ok(Flow::Return(Val::None));
                }
                if !equal(
                    world,
                    &op(world, Op::And, &granted, &desired).await?,
                    &desired,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        let end_9 = block(async {
            let mut each_10 = Each::of(world, &Val::tuple([file.clone(), folder.clone()])).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                descriptor = thing_11;
                if world.is_true(&descriptor).await? {
                    world
                        .call(
                            &world.get(&this, "advapi").await?,
                            "DestroyPrivateObjectSecurity",
                            Args::new([world
                                .call(&ctypes, "byref", Args::new([descriptor.clone()]))
                                .await?]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_9 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `pm.filesystem:_AclApi._own_impersonation_token`
fn acl_api_own_impersonation_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &this,
                        "_process_token",
                        Args::new([op(world, Op::Or, &Val::Int(2), &Val::Int(8)).await?]),
                    )
                    .await?,
                world.call(&wintypes, "HANDLE", Args::default()).await?,
            ]),
        )
        .await?;
        let token = part_1;
        let impersonation = part_2;
        if token.is_none() {
            return Ok(Val::None);
        }
        let done_3 = block(async {
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "advapi").await?,
                            "DuplicateToken",
                            Args::new([
                                token.clone(),
                                Val::Int(2),
                                world
                                    .call(
                                        &world.get(&this, "ctypes").await?,
                                        "byref",
                                        Args::new([impersonation.clone()]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            return Ok(Flow::Return(impersonation.clone()));
        })
        .await;
        let end_4 = block(async {
            world
                .call(
                    &world.get(&this, "kernel32").await?,
                    "CloseHandle",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `pm.filesystem:_AclApi.access_owed`
fn acl_api_access_owed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let root = locals.take("root");
        let staging = locals.take("staging");
        let tokens = list(vec![
            world
                .call(&this, "standard_user_token", Args::default())
                .await?,
            world
                .call(&this, "_own_impersonation_token", Args::default())
                .await?,
        ]);
        let done_1 = block(async {
            let [part_2, part_3] = unpack(world, &tokens).await?;
            let standard = part_2;
            let own = part_3;
            let descriptor = world
                .call(&this, "_descriptor", Args::new([root.clone()]))
                .await?;
            if standard.is_none() || own.is_none() || descriptor.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            if !matches!(
                world
                    .call(
                        &this,
                        "_tree_usable",
                        Args::new([descriptor.clone(), own.clone(), standard.clone()])
                            .with("staging", staging.clone())
                    )
                    .await?,
                Val::Bool(false)
            ) {
                return Ok(Flow::Return(Val::None));
            }
            let parent = world
                .call(
                    &this,
                    "_descriptor",
                    Args::new([world.get(&root, "parent").await?]),
                )
                .await?;
            let on_parent = if parent.is_none() {
                Val::None
            } else {
                world
                    .call(
                        &this,
                        "_check",
                        Args::new([
                            parent.clone(),
                            standard.clone(),
                            world.look_up("pm.filesystem:_MAXIMUM_ALLOWED").await?,
                        ]),
                    )
                    .await?
            };
            return Ok(Flow::Return(if on_parent.is_none() {
                Val::None
            } else {
                op(
                    world,
                    Op::Or,
                    &on_parent,
                    &world.look_up("pm.filesystem:_FILE_READ_EXECUTE").await?,
                )
                .await?
            }));
        })
        .await;
        let end_4 = block(async {
            let mut each_5 = Each::of(world, &tokens).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let token = thing_6;
                if world.is_true(&token).await? {
                    world
                        .call(
                            &world.get(&this, "kernel32").await?,
                            "CloseHandle",
                            Args::new([token.clone()]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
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

/// `pm.filesystem:_allow_ace`
fn allow_ace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sid = locals.take("sid");
        let mask = locals.take("mask");
        let header = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:bytes",
                Args::new([Val::tuple([
                    world.look_up("pm.filesystem:_ACCESS_ALLOWED").await?,
                    op(
                        world,
                        Op::Or,
                        &world.look_up("pm.filesystem:_OBJECT_INHERIT").await?,
                        &world.look_up("pm.filesystem:_CONTAINER_INHERIT").await?,
                    )
                    .await?,
                ])]),
            )
            .await?,
            &world
                .call(
                    &op(
                        world,
                        Op::Add,
                        &Val::Int(8),
                        &call(world, "builtins:len", Args::new([sid.clone()])).await?,
                    )
                    .await?,
                    "to_bytes",
                    Args::new([Val::Int(2), text("little")]),
                )
                .await?,
        )
        .await?;
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &header,
                &world
                    .call(
                        &op(world, Op::And, &mask, &Val::Int(4_294_967_295)).await?,
                        "to_bytes",
                        Args::new([Val::Int(4), text("little")]),
                    )
                    .await?,
            )
            .await?,
            &sid,
        )
        .await
    })
}

/// `pm.filesystem:_acl_bytes`
fn acl_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let aces = locals.take("aces");
        let body = world
            .call(&Val::from(Vec::new()), "join", Args::new([aces.clone()]))
            .await?;
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "builtins:bytes",
                            Args::new([Val::tuple([Val::Int(2), Val::Int(0)])]),
                        )
                        .await?,
                        &world
                            .call(
                                &op(
                                    world,
                                    Op::Add,
                                    &Val::Int(8),
                                    &call(world, "builtins:len", Args::new([body.clone()])).await?,
                                )
                                .await?,
                                "to_bytes",
                                Args::new([Val::Int(2), text("little")]),
                            )
                            .await?,
                    )
                    .await?,
                    &world
                        .call(
                            &call(world, "builtins:len", Args::new([aces.clone()])).await?,
                            "to_bytes",
                            Args::new([Val::Int(2), text("little")]),
                        )
                        .await?,
                )
                .await?,
                &Val::from(vec![0, 0]),
            )
            .await?,
            &body,
        )
        .await
    })
}

/// `pm.filesystem:retry_held`
fn retry_held(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let operation = locals.take("operation");
        let mut error = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.extend(
                    world
                        .items(&world.look_up("pm.filesystem:_HELD_RETRY_DELAYS").await?)
                        .await?,
                );
                all_3.push(Val::None);
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let delay = thing_2;
            let mut done_4 = block(async {
                return Ok(Flow::Return(
                    world.call(&operation, "__call__", Args::default()).await?,
                ));
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                    error = Val::from(error_5.clone());
                    done_4 = block(async {
                        if delay.is_none()
                            || (!contains(
                                world,
                                &world.look_up("pm.filesystem:_HELD_ERRNOS").await?,
                                &world.get(&error, "errno").await?,
                            )
                            .await?)
                        {
                            return Err(error_5.clone());
                        }
                        call(world, "time:sleep", Args::new([delay.clone()])).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `pm.filesystem:remove_tree`
fn remove_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let retry_writable = world.closure(
            "pm.filesystem:remove_tree.<locals>._retry_writable",
            &[],
            remove_tree_retry_writable,
            vec![
                Param {
                    name: "func",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "failed",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "error",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        );
        let handler = if ordered(
            world,
            &world.look_up("sys:version_info").await?,
            &Val::tuple([Val::Int(3), Val::Int(12)]),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            {
                let new_1 = NewDict::default();
                new_1.put(text("onexc"), retry_writable.clone());
                new_1.done()
            }
        } else {
            {
                let new_2 = NewDict::default();
                new_2.put(text("onerror"), retry_writable.clone());
                new_2.done()
            }
        };
        call(
            world,
            "shutil:rmtree",
            Args::new([call(world, "pm.filesystem:long_root", Args::new([path.clone()])).await?])
                .all_named(&handler, world)
                .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `pm.filesystem:remove_tree.<locals>._retry_writable`
fn remove_tree_retry_writable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let func = locals.take("func");
        let failed = locals.take("failed");
        let mut error = locals.take("error");
        error = if world
            .is_instance(&error, &world.name("builtins:tuple")?)
            .await?
        {
            item(world, &error, &Val::Int(1)).await?
        } else {
            error.clone()
        };
        if (!equal(world, &world.look_up("os:name").await?, &text("nt")).await?)
            || (!contains(
                world,
                &Val::tuple([
                    world.look_up("os:unlink").await?,
                    world.look_up("os:rmdir").await?,
                ]),
                &func,
            )
            .await?)
            || !(world
                .is_instance(&error, &world.name("builtins:PermissionError")?)
                .await?)
        {
            return Err(raised(world, &error).await);
        }
        call(
            world,
            "os:chmod",
            Args::new([failed.clone(), world.look_up("stat:S_IWRITE").await?])
                .all_named(
                    &if contains(
                        world,
                        &world.look_up("os:supports_follow_symlinks").await?,
                        &world.look_up("os:chmod").await?,
                    )
                    .await?
                    {
                        {
                            let new_1 = NewDict::default();
                            new_1.put(text("follow_symlinks"), Val::Bool(false));
                            new_1.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?,
        )
        .await?;
        world
            .call(&func, "__call__", Args::new([failed.clone()]))
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("pm.filesystem:is_junction", is_junction),
    code!("pm.filesystem:_long_form", long_form),
    code!("pm.filesystem:long_root", long_root),
    code!("pm.filesystem:native", native),
    code!("pm.filesystem:lock_fd", lock_fd),
    code!("pm.filesystem:unlock_fd", unlock_fd),
    code!("pm.filesystem:lock_path", lock_path),
    code!("pm.filesystem:lock_matches_path", lock_matches_path),
    code!("pm.filesystem:_lock_old_path", lock_old_path),
    code!("pm.filesystem:moved_lock", moved_lock),
    code!("pm.filesystem:read_bytes_or_none", read_bytes_or_none),
    code!("pm.filesystem:file_digest", file_digest),
    code!("pm.filesystem:durable_write_bytes", durable_write_bytes),
    code!("pm.filesystem:inherit_parent_acl", inherit_parent_acl),
    code!("pm.filesystem:_AclApi.__init__", acl_api_init),
    code!("pm.filesystem:_AclApi.set_dacl", acl_api_set_dacl),
    code!(
        "pm.filesystem:_AclApi._process_token",
        acl_api_process_token
    ),
    code!(
        "pm.filesystem:_AclApi.token_user_sid",
        acl_api_token_user_sid
    ),
    code!("pm.filesystem:_AclApi._descriptor", acl_api_descriptor),
    code!("pm.filesystem:_AclApi._check", acl_api_check),
    code!("pm.filesystem:_AclApi._tree_usable", acl_api_tree_usable),
    code!(
        "pm.filesystem:_AclApi._own_impersonation_token",
        acl_api_own_impersonation_token
    ),
    code!("pm.filesystem:_AclApi.access_owed", acl_api_access_owed),
    code!("pm.filesystem:_allow_ace", allow_ace),
    code!("pm.filesystem:_acl_bytes", acl_bytes),
    code!("pm.filesystem:retry_held", retry_held),
    code!("pm.filesystem:remove_tree", remove_tree),
];
