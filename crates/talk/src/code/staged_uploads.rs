//! `hermes_cli.staged_uploads` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.staged_uploads:_safe_filename`
fn safe_filename(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let name = call(
            world,
            "hermes_cli.staged_uploads:Path",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = value.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("attachment")
                    }
                }]),
            )
            .await?]),
        )
        .await?;
        let stem = {
            let first_2 = world
                .call(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.staged_uploads:_SAFE_FILENAME")
                                .await?,
                            "sub",
                            Args::new([text("-"), world.get(&name, "stem").await?]),
                        )
                        .await?,
                    "strip",
                    Args::new([text(".-")]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("attachment")
            }
        };
        let suffix = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.staged_uploads:_SAFE_FILENAME")
                                .await?,
                            "sub",
                            Args::new([text("-"), world.get(&name, "suffix").await?]),
                        )
                        .await?,
                    "rstrip",
                    Args::new([text(".-")]),
                )
                .await?,
            &slice(world, Val::None, Val::Int(119), Val::None).await?,
        )
        .await?;
        op(
            world,
            Op::Add,
            &item(
                world,
                &stem,
                &slice(
                    world,
                    Val::None,
                    op(
                        world,
                        Op::Sub,
                        &Val::Int(120),
                        &call(world, "builtins:len", Args::new([suffix.clone()])).await?,
                    )
                    .await?,
                    Val::None,
                )
                .await?,
            )
            .await?,
            &suffix,
        )
        .await
    })
}

/// `hermes_cli.staged_uploads:_prune_stale_uploads`
fn prune_stale_uploads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let now = locals.take("now");
        let cutoff = op(
            world,
            Op::Sub,
            &if now.is_none() {
                call(world, "time:time", Args::default()).await?
            } else {
                now.clone()
            },
            &world
                .look_up("hermes_cli.staged_uploads:_UPLOAD_RETENTION_SECONDS")
                .await?,
        )
        .await?;
        let mut entries = Val::None;
        let mut done_1 = block(async {
            entries = call(
                world,
                "builtins:list",
                Args::new([world.call(&root, "iterdir", Args::default()).await?]),
            )
            .await?;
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut metadata = Val::None;
        let mut each_3 = Each::of(world, &entries).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let entry = thing_4;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&entry, "name").await?,
                            "startswith",
                            Args::new([world
                                .look_up("hermes_cli.staged_uploads:_STAGED_PREFIX")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let mut done_5 = block(async {
                metadata = world
                    .call(
                        &entry,
                        "stat",
                        Args::default().with("follow_symlinks", Val::Bool(false)),
                    )
                    .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "stat:S_ISREG",
                            Args::new([world.get(&metadata, "st_mode").await?]),
                        )
                        .await?,
                    )
                    .await?
                    && (ordered(
                        world,
                        &world.get(&metadata, "st_mtime").await?,
                        &cutoff,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                {
                    world.call(&entry, "unlink", Args::default()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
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
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.staged_uploads:removed_on_failure`
fn removed_on_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    let scope_3 = call(
                        world,
                        "hermes_cli.staged_uploads:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_3).await?;
                    let done_4 = block(async {
                        world
                            .call(
                                &target,
                                "unlink",
                                Args::default().with("missing_ok", Val::Bool(true)),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_3, done_4).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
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
        Ok(Val::None)
    })
}

/// `hermes_cli.staged_uploads:resolve_upload_home`
fn resolve_upload_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let assert_named_profile_home_live = world
            .look_up("hermes_constants:assert_named_profile_home_live")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let mut home = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.staged_uploads:_is_current_profile",
                    Args::new([profile.clone()]),
                )
                .await?,
            )
            .await?
        {
            home = world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?;
        } else {
            home = call(
                world,
                "hermes_cli.staged_uploads:_resolve_profile_dir",
                Args::new([world.call(&profile, "strip", Args::default()).await?]),
            )
            .await?;
        }
        let mut done_1 = block(async {
            world
                .call(
                    &assert_named_profile_home_live,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.staged_uploads:HTTPException",
                            Args::default()
                                .with("status_code", Val::Int(404))
                                .with("detail", text("Profile home is unavailable")),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(home.clone())
    })
}

/// `hermes_cli.staged_uploads:ensure_profile_subdir`
fn ensure_profile_subdir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        let denied = locals.take("denied");
        let failed = locals.take("failed");
        let mode = locals.take("mode");
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        let directory = op(world, Op::Div, &home, &name).await?;
        let mut done_1 = block(async {
            world
                .call(
                    &mkdir_under_hermes_home,
                    "__call__",
                    Args::new([directory.clone()]),
                )
                .await?;
            if !mode.is_none() {
                world
                    .call(&directory, "chmod", Args::new([mode.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.staged_uploads:HTTPException",
                            Args::default()
                                .with("status_code", Val::Int(404))
                                .with("detail", text("Profile was deleted during upload")),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:PermissionError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.staged_uploads:HTTPException",
                            Args::default()
                                .with("status_code", Val::Int(403))
                                .with("detail", denied.clone()),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.staged_uploads:HTTPException",
                            Args::default()
                                .with("status_code", Val::Int(500))
                                .with("detail", {
                                    let mut shown_3 = String::new();
                                    shown_3 += &shown(world, &failed, ' ', "").await?;
                                    shown_3.push_str(": ");
                                    shown_3 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_3)
                                }),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(directory.clone())
    })
}

/// `hermes_cli.staged_uploads:publish_staged_upload`
fn publish_staged_upload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let staged = locals.take("staged");
        let profile_home = locals.take("profile_home");
        let filename = locals.take("filename");
        let assert_named_profile_home_live = world
            .look_up("hermes_constants:assert_named_profile_home_live")
            .await?;
        let upload_root = call(
            world,
            "hermes_cli.staged_uploads:ensure_profile_subdir",
            Args::new([
                profile_home.clone(),
                world
                    .look_up("hermes_cli.staged_uploads:_UPLOADS_DIR")
                    .await?,
            ])
            .with("denied", text("Upload directory is not writable"))
            .with("failed", text("Could not create upload directory"))
            .with("mode", Val::Int(448)),
        )
        .await?;
        call(
            world,
            "hermes_cli.staged_uploads:_prune_stale_uploads",
            Args::new([upload_root.clone()]),
        )
        .await?;
        let target = op(world, Op::Div, &upload_root, &{
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .look_up("hermes_cli.staged_uploads:_STAGED_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &call(world, "secrets:token_hex", Args::new([Val::Int(8)])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("-");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.staged_uploads:_safe_filename",
                    Args::new([filename.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
        .await?;
        let mut done_2 = block(async {
            let scope_3 = call(
                world,
                "hermes_cli.staged_uploads:removed_on_failure",
                Args::new([target.clone()]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let fd = call(
                    world,
                    "os:open",
                    Args::new([
                        target.clone(),
                        op(
                            world,
                            Op::Or,
                            &op(
                                world,
                                Op::Or,
                                &world.look_up("os:O_WRONLY").await?,
                                &world.look_up("os:O_CREAT").await?,
                            )
                            .await?,
                            &world.look_up("os:O_EXCL").await?,
                        )
                        .await?,
                        Val::Int(384),
                    ]),
                )
                .await?;
                let scope_5 = call(world, "os:fdopen", Args::new([fd.clone(), text("wb")])).await?;
                let entered_7 = enter(world, &scope_5).await?;
                let done_6 = block(async {
                    let handle = entered_7;
                    world
                        .call(&staged, "seek", Args::new([Val::Int(0)]))
                        .await?;
                    let mut chunk = Val::None;
                    while world
                        .is_true(&{
                            chunk = world
                                .call(
                                    &staged,
                                    "read",
                                    Args::new([world
                                        .look_up("hermes_cli.staged_uploads:_CHUNK_BYTES")
                                        .await?]),
                                )
                                .await?;
                            chunk.clone()
                        })
                        .await?
                    {
                        world
                            .call(&handle, "write", Args::new([chunk.clone()]))
                            .await?;
                    }
                    world.call(&handle, "flush", Args::default()).await?;
                    call(
                        world,
                        "os:fsync",
                        Args::new([world.call(&handle, "fileno", Args::default()).await?]),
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
                world
                    .call(
                        &assert_named_profile_home_live,
                        "__call__",
                        Args::new([profile_home.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(target.clone()));
        })
        .await;
        if let Err(error_8) = &done_2 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:FileNotFoundError")?).await? {
                let exc = Val::from(error_8.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.staged_uploads:HTTPException",
                            Args::default()
                                .with("status_code", Val::Int(404))
                                .with("detail", text("Profile was deleted during upload")),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_8.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.staged_uploads:HTTPException",
                            Args::default()
                                .with("status_code", Val::Int(500))
                                .with("detail", {
                                    let mut shown_9 = String::new();
                                    shown_9.push_str("Could not stage file: ");
                                    shown_9 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_9)
                                }),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.staged_uploads:staged_upload_descriptor`
fn staged_upload_descriptor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let profile_home = locals.take("profile_home");
        let install_id = call(
            world,
            "hermes_cli.staged_uploads:get_install_id",
            Args::default(),
        )
        .await?;
        if !world.is_true(&install_id).await? {
            return Ok(Val::None);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("install_id"), install_id.clone());
            new_1.put(
                text("path"),
                call(world, "builtins:str", Args::new([path.clone()])).await?,
            );
            new_1.put(
                text("profile_home"),
                call(world, "builtins:str", Args::new([profile_home.clone()])).await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.staged_uploads:parse_staged_upload`
fn parse_staged_upload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let descriptor = locals.take("descriptor");
        if !(world
            .is_instance(&descriptor, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid staged upload")]),
                )
                .await?,
            )
            .await);
        }
        let install_id = call(
            world,
            "hermes_cli.staged_uploads:get_install_id",
            Args::default(),
        )
        .await?;
        if !world.is_true(&install_id).await?
            || (!equal(
                world,
                &world
                    .call(&descriptor, "get", Args::new([text("install_id")]))
                    .await?,
                &install_id,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("Staged attachment belongs to another Hermes backend; select the file again")])).await?).await);
        }
        let raw_home = world
            .call(&descriptor, "get", Args::new([text("profile_home")]))
            .await?;
        let raw_path = world
            .call(&descriptor, "get", Args::new([text("path")]))
            .await?;
        if !(world
            .is_instance(&raw_home, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&raw_home).await?
            || !(world
                .is_instance(&raw_path, &world.name("builtins:str")?)
                .await?)
            || !world.is_true(&raw_path).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid staged upload source")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([raw_home.clone(), raw_path.clone()]))
    })
}

/// `hermes_cli.staged_uploads:resolve_staged_upload`
fn resolve_staged_upload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let raw_path = locals.take("raw_path");
        let assert_named_profile_home_live = world
            .look_up("hermes_constants:assert_named_profile_home_live")
            .await?;
        world
            .call(
                &assert_named_profile_home_live,
                "__call__",
                Args::new([home.clone()]),
            )
            .await?;
        let mut source = call(
            world,
            "hermes_cli.staged_uploads:Path",
            Args::new([raw_path.clone()]),
        )
        .await?;
        if world
            .is_true(&world.call(&source, "is_symlink", Args::default()).await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("staged upload is no longer a regular file")]),
                )
                .await?,
            )
            .await);
        }
        source = world
            .call(
                &source,
                "resolve",
                Args::default().with("strict", Val::Bool(true)),
            )
            .await?;
        if (!equal(
            world,
            &world.get(&source, "parent").await?,
            &world
                .call(
                    &op(
                        world,
                        Op::Div,
                        &home,
                        &world
                            .look_up("hermes_cli.staged_uploads:_UPLOADS_DIR")
                            .await?,
                    )
                    .await?,
                    "resolve",
                    Args::default().with("strict", Val::Bool(true)),
                )
                .await?,
        )
        .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&source, "name").await?,
                            "startswith",
                            Args::new([world
                                .look_up("hermes_cli.staged_uploads:_STAGED_PREFIX")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
            || !(world
                .is_true(&world.call(&source, "is_file", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("staged upload is outside its source profile")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &world
                .get(
                    &world.call(&source, "stat", Args::default()).await?,
                    "st_size",
                )
                .await?,
            &world
                .look_up("hermes_cli.staged_uploads:WEBAPP_ATTACHMENT_MAX_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "staged upload exceeds the browser attachment size limit",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(source.clone())
    })
}

/// `hermes_cli.staged_uploads:is_staged_upload`
fn is_staged_upload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let target = locals.take("target");
        let mut uploads = Val::None;
        let mut done_1 = block(async {
            uploads = world
                .call(
                    &op(
                        world,
                        Op::Div,
                        &home,
                        &world
                            .look_up("hermes_cli.staged_uploads:_UPLOADS_DIR")
                            .await?,
                    )
                    .await?,
                    "resolve",
                    Args::default().with("strict", Val::Bool(true)),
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
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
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
        Ok({
            let first_4 =
                Val::Bool(equal(world, &world.get(&target, "parent").await?, &uploads).await?);
            if world.is_true(&first_4).await? {
                {
                    let first_3 = world
                        .call(
                            &world.get(&target, "name").await?,
                            "startswith",
                            Args::new([world
                                .look_up("hermes_cli.staged_uploads:_STAGED_PREFIX")
                                .await?]),
                        )
                        .await?;
                    if world.is_true(&first_3).await? {
                        world.call(&target, "is_file", Args::default()).await?
                    } else {
                        first_3
                    }
                }
            } else {
                first_4
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.staged_uploads:_safe_filename", safe_filename),
    code!(
        "hermes_cli.staged_uploads:_prune_stale_uploads",
        prune_stale_uploads
    ),
    code!(
        "hermes_cli.staged_uploads:removed_on_failure",
        removed_on_failure
    ),
    code!(
        "hermes_cli.staged_uploads:resolve_upload_home",
        resolve_upload_home
    ),
    code!(
        "hermes_cli.staged_uploads:ensure_profile_subdir",
        ensure_profile_subdir
    ),
    code!(
        "hermes_cli.staged_uploads:publish_staged_upload",
        publish_staged_upload
    ),
    code!(
        "hermes_cli.staged_uploads:staged_upload_descriptor",
        staged_upload_descriptor
    ),
    code!(
        "hermes_cli.staged_uploads:parse_staged_upload",
        parse_staged_upload
    ),
    code!(
        "hermes_cli.staged_uploads:resolve_staged_upload",
        resolve_staged_upload
    ),
    code!(
        "hermes_cli.staged_uploads:is_staged_upload",
        is_staged_upload
    ),
];
