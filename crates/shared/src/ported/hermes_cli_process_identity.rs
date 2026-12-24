//! `hermes_cli.process_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.process_identity:install_id`
fn install_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut project_root = locals.take("project_root");
        if project_root.is_none() {
            let project_root_str = world
                .look_up("hermes_cli._startup_fast:project_root_str")
                .await?;
            project_root = call(
                world,
                "hermes_cli.process_identity:Path",
                Args::new([world
                    .call(&project_root_str, "__call__", Args::default())
                    .await?]),
            )
            .await?;
        }
        let mut canonical = Val::None;
        let mut done_1 = block(async {
            canonical = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.process_identity:Path",
                                    Args::new([project_root.clone()]),
                                )
                                .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?]),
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
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    canonical = world
                        .call(
                            &call(world, "builtins:str", Args::new([project_root.clone()])).await?,
                            "lower",
                            Args::default(),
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
        item(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world
                            .call(
                                &canonical,
                                "encode",
                                Args::new([text("utf-8"), text("replace")]),
                            )
                            .await?]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
            &slice(world, Val::None, Val::Int(12), Val::None).await?,
        )
        .await
    })
}

/// `hermes_cli.process_identity:process_birth`
fn process_birth(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let psutil = world.look_up("psutil").await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([psutil.clone(), text("MACOS"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            let platform_proc = call(
                world,
                "builtins:getattr",
                Args::new([proc.clone(), text("_proc"), Val::None]),
            )
            .await?;
            if !platform_proc.is_none() {
                let mut done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "builtins:float",
                            Args::new([world
                                .call(
                                    &platform_proc,
                                    "create_time",
                                    Args::default().with("monotonic", Val::Bool(true)),
                                )
                                .await?]),
                        )
                        .await?,
                    ));
                })
                .await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                        done_1 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_1? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
        }
        call(
            world,
            "builtins:float",
            Args::new([world.call(&proc, "create_time", Args::default()).await?]),
        )
        .await
    })
}

/// `hermes_cli.process_identity:worker_birth`
fn worker_birth(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let psutil = world.look_up("psutil").await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([psutil.clone(), text("LINUX"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "builtins:float",
                Args::new([world
                    .call(
                        &world.get(&proc, "_proc").await?,
                        "create_time",
                        Args::default().with("monotonic", Val::Bool(true)),
                    )
                    .await?]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.process_identity:process_birth",
            Args::new([proc.clone()]),
        )
        .await
    })
}

/// `hermes_cli.process_identity:boot_start`
fn boot_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let psutil = world.look_up("psutil").await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([psutil.clone(), text("LINUX"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "builtins:float",
                Args::new([world
                    .call(
                        &world.get(&proc, "_proc").await?,
                        "create_time",
                        Args::default().with("monotonic", Val::Bool(true)),
                    )
                    .await?]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:_process_create_time`
fn process_create_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.process_identity:process_birth",
                    Args::new([world
                        .call(
                            &psutil,
                            "Process",
                            Args::new([if pid.is_none() {
                                call(world, "os:getpid", Args::default()).await?
                            } else {
                                pid.clone()
                            }]),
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

/// `hermes_cli.process_identity:_live_boot_id`
fn live_boot_id(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Ok(Flow::Return({
                let first_2 = world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.process_identity:Path",
                                    Args::new([text("/proc/sys/kernel/random/boot_id")]),
                                )
                                .await?,
                                "read_text",
                                Args::default().with("encoding", text("utf-8")),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::None
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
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

/// `hermes_cli.process_identity:_entry_boot`
fn entry_boot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let key = locals.take("key");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&entry, "get", Args::new([text("boot_id")]))
                    .await?,
                call(
                    world,
                    "hermes_cli.process_identity:_live_boot_id",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await?;
        let recorded = part_1;
        let live = part_2;
        if !(world
            .is_instance(&recorded, &world.name("builtins:str")?)
            .await?)
            || live.is_none()
        {
            return Ok(Val::None);
        }
        Ok(if equal(world, &recorded, &live).await? {
            world.call(&entry, "get", Args::new([key.clone()])).await?
        } else {
            world
                .look_up("hermes_cli.process_identity:_EARLIER_BOOT")
                .await?
        })
    })
}

/// `hermes_cli.process_identity:_verified_boot_start`
fn verified_boot_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let create_time = locals.take("create_time");
        if !(world
            .is_instance(&pid, &world.name("builtins:int")?)
            .await?)
            || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || create_time.is_none()
            || (call(
                world,
                "hermes_cli.process_identity:_live_boot_id",
                Args::default(),
            )
            .await?
            .is_none())
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            let proc = world
                .call(&psutil, "Process", Args::new([pid.clone()]))
                .await?;
            return Ok(Flow::Return(
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.process_identity:_same_incarnation",
                            Args::new([proc.clone(), create_time.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "hermes_cli.process_identity:boot_start",
                        Args::new([proc.clone()]),
                    )
                    .await?
                } else {
                    Val::None
                },
            ));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:build_spawn_tag`
fn build_spawn_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let purpose = locals.take("purpose");
        let project_root = locals.take("project_root");
        let create = call(
            world,
            "hermes_cli.process_identity:_process_create_time",
            Args::default(),
        )
        .await?;
        let create_part = if !create.is_none() {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &create, ' ', ".3f").await?;
                Val::from(shown_1)
            }
        } else {
            text("-")
        };
        world
            .call(
                &text(":"),
                "join",
                Args::new([Val::tuple([
                    world
                        .look_up("hermes_cli.process_identity:_TAG_VERSION")
                        .await?,
                    call(
                        world,
                        "hermes_cli.process_identity:install_id",
                        Args::new([project_root.clone()]),
                    )
                    .await?,
                    purpose.clone(),
                    call(
                        world,
                        "builtins:str",
                        Args::new([call(world, "os:getpid", Args::default()).await?]),
                    )
                    .await?,
                    create_part.clone(),
                ])]),
            )
            .await
    })
}

/// `hermes_cli.process_identity:spawn_env`
fn spawn_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let purpose = locals.take("purpose");
        let project_root = locals.take("project_root");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                world
                    .look_up("hermes_cli.process_identity:SPAWN_ENV_VAR")
                    .await?,
                call(
                    world,
                    "hermes_cli.process_identity:build_spawn_tag",
                    Args::new([purpose.clone()]).with("project_root", project_root.clone()),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.process_identity:parse_spawn_tag`
fn parse_spawn_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let parts = if world
            .is_instance(&raw, &world.name("builtins:str")?)
            .await?
        {
            world.call(&raw, "split", Args::new([text(":")])).await?
        } else {
            list(vec![])
        };
        if (!equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(5),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &parts, &Val::Int(0)).await?,
                &world
                    .look_up("hermes_cli.process_identity:_TAG_VERSION")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3, part_4, part_5] = unpack(world, &parts).await?;
        let _unused = part_1;
        let install = part_2;
        let purpose = part_3;
        let pid_s = part_4;
        let create_s = part_5;
        if !world.is_true(&install).await? || !world.is_true(&purpose).await? {
            return Ok(Val::None);
        }
        let mut pid = Val::None;
        let mut create = Val::None;
        let mut done_6 = block(async {
            pid = call(world, "builtins:int", Args::new([pid_s.clone()])).await?;
            create = if equal(world, &create_s, &text("-")).await? {
                Val::None
            } else {
                call(world, "builtins:float", Args::new([create_s.clone()])).await?
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:ValueError")?).await? {
                done_6 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                call(
                    world,
                    "hermes_cli.process_identity:SpawnTag",
                    Args::new([
                        install.clone(),
                        purpose.clone(),
                        pid.clone(),
                        create.clone(),
                    ]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.process_identity:spawned_by_this_process`
fn spawned_by_this_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let psutil = world.look_up("psutil").await?;
        let mut tag = Val::None;
        let mut done_1 = block(async {
            tag = call(
                world,
                "hermes_cli.process_identity:parse_spawn_tag",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &psutil,
                                        "Process",
                                        Args::new([call(
                                            world,
                                            "builtins:int",
                                            Args::new([pid.clone()]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                "environ",
                                Args::default(),
                            )
                            .await?,
                        "get",
                        Args::new([world
                            .look_up("hermes_cli.process_identity:SPAWN_ENV_VAR")
                            .await?]),
                    )
                    .await?]),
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
                    world.get(&psutil, "Error").await?,
                    world.name("builtins:OSError")?,
                    world.name("builtins:SystemError")?,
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
        if tag.is_none()
            || (!equal(
                world,
                &world.get(&tag, "spawner_pid").await?,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mine = call(
            world,
            "hermes_cli.process_identity:_process_create_time",
            Args::default(),
        )
        .await?;
        Ok(Val::Bool(
            (world.get(&tag, "spawner_create").await?.is_none())
                || mine.is_none()
                || (ordered(
                    world,
                    &call(
                        world,
                        "builtins:abs",
                        Args::new([op(
                            world,
                            Op::Sub,
                            &world.get(&tag, "spawner_create").await?,
                            &mine,
                        )
                        .await?]),
                    )
                    .await?,
                    &Val::Float(2.0),
                    std::cmp::Ordering::is_lt,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.process_identity:_ledger_path`
fn ledger_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            return Ok(Flow::Return(
                op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_cli.process_identity:Path",
                        Args::new([world
                            .call(&get_default_hermes_root, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.process_identity:LEDGER_FILENAME")
                        .await?,
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    let get_hermes_home =
                        world.look_up("hermes_cli.config:get_hermes_home").await?;
                    return Ok(Flow::Return(
                        op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "hermes_cli.process_identity:Path",
                                Args::new([world
                                    .call(&get_hermes_home, "__call__", Args::default())
                                    .await?]),
                            )
                            .await?,
                            &world
                                .look_up("hermes_cli.process_identity:LEDGER_FILENAME")
                                .await?,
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

/// `hermes_cli.process_identity:_read_ledger`
fn read_ledger(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut text_ = Val::None;
        let mut done_1 = block(async {
            text_ = world
                .call(
                    &path,
                    "read_text",
                    Args::default().with("encoding", text("utf-8-sig")),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:UnicodeError")?,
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
        if !(world
            .is_true(&world.call(&text_, "strip", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let mut parsed = Val::None;
        let mut done_3 = block(async {
            parsed = call(world, "json:loads", Args::new([text_.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&parsed, &world.name("builtins:list")?)
                .await?
            {
                list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &parsed).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let e = thing_7;
                        if !(world.is_instance(&e, &world.name("builtins:dict")?).await?) {
                            continue;
                        }
                        all_5.push(e.clone());
                    }
                    all_5
                })
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.process_identity:_read_ledger_or_quarantine`
fn read_ledger_or_quarantine(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let entries = call(
            world,
            "hermes_cli.process_identity:_read_ledger",
            Args::new([path.clone()]),
        )
        .await?;
        if entries.is_none() {
            let parked = world
                .call(
                    &path,
                    "with_suffix",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world.get(&path, "suffix").await?,
                        &text(".corrupt"),
                    )
                    .await?]),
                )
                .await?;
            let mut done_1 = block(async {
                call(
                    world,
                    "os:replace",
                    Args::new([path.clone(), parked.clone()]),
                )
                .await?;
                world
                    .call(
                        &world.look_up("hermes_cli.process_identity:logger").await?,
                        "warning",
                        Args::new([
                            text("spawn ledger was unreadable; moved to %s"),
                            parked.clone(),
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(entries.clone())
    })
}

/// `hermes_cli.process_identity:_same_incarnation`
fn same_incarnation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let create_time = locals.take("create_time");
        let boot = locals.take("boot");
        let mut live_boot = Val::None;
        if !boot.is_none()
            && (!{
                live_boot = call(
                    world,
                    "hermes_cli.process_identity:boot_start",
                    Args::new([proc.clone()]),
                )
                .await?;
                live_boot.clone()
            }
            .is_none())
        {
            return Ok(Val::Bool(
                equal(
                    world,
                    &live_boot,
                    &call(world, "builtins:float", Args::new([boot.clone()])).await?,
                )
                .await?,
            ));
        }
        Ok(Val::Bool(
            create_time.is_none()
                || (ordered(
                    world,
                    &call(
                        world,
                        "builtins:abs",
                        Args::new([op(
                            world,
                            Op::Sub,
                            &call(
                                world,
                                "hermes_cli.process_identity:process_birth",
                                Args::new([proc.clone()]),
                            )
                            .await?,
                            &call(world, "builtins:float", Args::new([create_time.clone()]))
                                .await?,
                        )
                        .await?]),
                    )
                    .await?,
                    &Val::Float(2.0),
                    std::cmp::Ordering::is_lt,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.process_identity:_pid_alive_matches`
fn pid_alive_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let create_time = locals.take("create_time");
        let strict = locals.take("strict");
        let boot = locals.take("boot");
        let mut psutil = Val::None;
        let mut done_1 = block(async {
            psutil = world.look_up("psutil").await?;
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
        let mut done_3 = block(async {
            let proc = world
                .call(
                    &psutil,
                    "Process",
                    Args::new([call(world, "builtins:int", Args::new([pid.clone()])).await?]),
                )
                .await?;
            if world.is_true(&strict).await? {
                if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
                    return Ok(Flow::Return({
                        let first_5 = Val::Bool(!create_time.is_none());
                        if world.is_true(&first_5).await? {
                            {
                                let first_4 = Val::Bool(
                                    equal(
                                        world,
                                        &call(
                                            world,
                                            "hermes_cli.process_identity:process_birth",
                                            Args::new([proc.clone()]),
                                        )
                                        .await?,
                                        &create_time,
                                    )
                                    .await?,
                                );
                                if world.is_true(&first_4).await? {
                                    world.call(&proc, "is_running", Args::default()).await?
                                } else {
                                    first_4
                                }
                            }
                        } else {
                            first_5
                        }
                    }));
                }
                return Ok(Flow::Return({
                    let first_8 = Val::Bool(!create_time.is_none());
                    if world.is_true(&first_8).await? {
                        {
                            let first_7 = Val::Bool(
                                equal(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.process_identity:process_birth",
                                        Args::new([proc.clone()]),
                                    )
                                    .await?,
                                    &create_time,
                                )
                                .await?,
                            );
                            if world.is_true(&first_7).await? {
                                {
                                    let first_6 =
                                        world.call(&proc, "is_running", Args::default()).await?;
                                    if world.is_true(&first_6).await? {
                                        Val::Bool(
                                            !equal(
                                                world,
                                                &world
                                                    .call(&proc, "status", Args::default())
                                                    .await?,
                                                &world.get(&psutil, "STATUS_ZOMBIE").await?,
                                            )
                                            .await?,
                                        )
                                    } else {
                                        first_6
                                    }
                                }
                            } else {
                                first_7
                            }
                        }
                    } else {
                        first_8
                    }
                }));
            }
            return Ok(Flow::Return({
                let first_9 = call(
                    world,
                    "hermes_cli.process_identity:_same_incarnation",
                    Args::new([proc.clone(), create_time.clone(), boot.clone()]),
                )
                .await?;
                if world.is_true(&first_9).await? {
                    Val::Bool(
                        (equal(world, &world.look_up("os:name").await?, &text("nt")).await?)
                            || (!equal(
                                world,
                                &world.call(&proc, "status", Args::default()).await?,
                                &call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        psutil.clone(),
                                        text("STATUS_ZOMBIE"),
                                        text("zombie"),
                                    ]),
                                )
                                .await?,
                            )
                            .await?),
                    )
                } else {
                    first_9
                }
            }));
        })
        .await;
        if let Err(error_10) = &done_3 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &world.get(&psutil, "NoSuchProcess").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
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

/// `hermes_cli.process_identity:register_self`
fn register_self(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let purpose = locals.take("purpose");
        let project_root = locals.take("project_root");
        let detail = locals.take("detail");
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let tag = call(
            world,
            "hermes_cli.process_identity:parse_spawn_tag",
            Args::new([call(
                world,
                "os:environ.get",
                Args::new([world
                    .look_up("hermes_cli.process_identity:SPAWN_ENV_VAR")
                    .await?]),
            )
            .await?]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &if world.is_true(&tag).await? {
                Val::tuple([
                    world.get(&tag, "spawner_pid").await?,
                    world.get(&tag, "spawner_create").await?,
                ])
            } else {
                call(
                    world,
                    "hermes_cli.process_identity:_desktop_spawner_identity",
                    Args::default(),
                )
                .await?
            },
        )
        .await?;
        let spawner_pid = part_1;
        let spawner_create = part_2;
        let entry = call(
            world,
            "hermes_cli.process_identity:_new_entry",
            Args::new([
                call(world, "os:getpid", Args::default()).await?,
                call(
                    world,
                    "hermes_cli.process_identity:_process_create_time",
                    Args::default(),
                )
                .await?,
                purpose.clone(),
                project_root.clone(),
                spawner_pid.clone(),
                spawner_create.clone(),
            ]),
        )
        .await?;
        world
            .set(
                &entry,
                "spawner_boot",
                call(
                    world,
                    "hermes_cli.process_identity:_verified_boot_start",
                    Args::new([spawner_pid.clone(), spawner_create.clone()]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &entry,
                "hermes_home",
                world
                    .call(&hermes_home_key, "__call__", Args::default())
                    .await?,
            )
            .await?;
        if world.is_true(&detail).await? {
            let mut done_3 = block(async {
                world
                    .set(
                        &entry,
                        "host",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_4 = world
                                    .call(&detail, "get", Args::new([text("host")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?;
                world
                    .set(
                        &entry,
                        "port",
                        if !world
                            .call(&detail, "get", Args::new([text("port")]))
                            .await?
                            .is_none()
                        {
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &detail, &text("port")).await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    )
                    .await?;
                world
                    .set(
                        &entry,
                        "profile",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 = world
                                    .call(&detail, "get", Args::new([text("profile")]))
                                    .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?;
                world
                    .set(
                        &entry,
                        "isolated",
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(&detail, "get", Args::new([text("isolated")]))
                                .await?]),
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut done_7 = block(async {
            let sys = world.look_up("sys").await?;
            world
                .set(
                    &entry,
                    "argv",
                    world
                        .call(
                            &text(" "),
                            "join",
                            Args::new([item(
                                world,
                                &world.get(&sys, "argv").await?,
                                &slice(world, Val::None, Val::Int(10), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_7 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.process_identity:_append_entry",
            Args::new([entry.clone()]),
        )
        .await
    })
}

/// `hermes_cli.process_identity:is_desktop_owned_backend`
fn is_desktop_owned_backend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        if !equal(
            world,
            &call(world, "os:environ.get", Args::new([text("HERMES_DESKTOP")])).await?,
            &text("1"),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_DASHBOARD_SESSION_TOKEN")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let is_desktop_ssh_backend_argv = world
            .look_up("hermes_cli._startup_fast:is_desktop_ssh_backend_argv")
            .await?;
        world
            .call(
                &is_desktop_ssh_backend_argv,
                "__call__",
                Args::new([call(
                    world,
                    "builtins:list",
                    Args::new([if argv.is_none() {
                        item(
                            world,
                            &world.look_up("sys:argv").await?,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?
                    } else {
                        argv.clone()
                    }]),
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.process_identity:serving_local_desktop`
fn serving_local_desktop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let active = locals.take("active");
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.process_identity:_SERVING_LOCAL_DESKTOP")
                    .await?,
                "set",
                Args::new([{
                    let first_1 = call(world, "builtins:bool", Args::new([active.clone()])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.process_identity:_SERVING_LOCAL_DESKTOP")
                                    .await?,
                                "get",
                                Args::default(),
                            )
                            .await?
                    }
                }]),
            )
            .await?;
        let done_2 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_3 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.process_identity:_SERVING_LOCAL_DESKTOP")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_3 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:serves_local_desktop_now`
fn serves_local_desktop_now(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("hermes_cli.process_identity:_SERVING_LOCAL_DESKTOP")
                    .await?,
                "get",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.process_identity:local_desktop_client`
fn local_desktop_client(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let declared = locals.take("declared");
        Ok({
            let first_3 = Val::Bool(matches!(declared.clone(), Val::Bool(true)));
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(
                        world
                            .is_instance(&identity, &world.name("builtins:dict")?)
                            .await?,
                    );
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(
                                equal(
                                    world,
                                    &world
                                        .call(&identity, "get", Args::new([text("provider")]))
                                        .await?,
                                    &text("local"),
                                )
                                .await?,
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(matches!(
                                    world
                                        .call(
                                            &identity,
                                            "get",
                                            Args::new([text("native_bootstrap")])
                                        )
                                        .await?,
                                    Val::Bool(true)
                                ))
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

/// `hermes_cli.process_identity:_desktop_spawner_identity`
fn desktop_spawner_identity(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut spawner_pid = Val::None;
        let mut done_1 = block(async {
            spawner_pid = call(
                world,
                "builtins:int",
                Args::new([call(
                    world,
                    "os:environ.get",
                    Args::new([text("HERMES_PARENT_PID"), text("")]),
                )
                .await?]),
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
                    spawner_pid = Val::Int(0);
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
        if ordered(world, &spawner_pid, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let marker = call(
            world,
            "os:environ.get",
            Args::new([text("HERMES_PARENT_START_MARKER"), text("")]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&marker, "startswith", Args::new([text("winms:")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([spawner_pid.clone(), Val::None]));
        }
        let mut done_3 = block(async {
            return Ok(Flow::Return(Val::tuple([
                spawner_pid.clone(),
                op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([item(
                            world,
                            &world
                                .call(&marker, "split", Args::new([text(":"), Val::Int(1)]))
                                .await?,
                            &Val::Int(1),
                        )
                        .await?]),
                    )
                    .await?,
                    &Val::Float(1000.0),
                )
                .await?,
            ])));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::tuple([spawner_pid.clone(), Val::None])));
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

/// `hermes_cli.process_identity:_new_entry`
fn new_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let create_time = locals.take("create_time");
        let purpose = locals.take("purpose");
        let project_root = locals.take("project_root");
        let spawner_pid = locals.take("spawner_pid");
        let spawner_create = locals.take("spawner_create");
        call(
            world,
            "hermes_cli.process_identity:LedgerEntry",
            Args::new([
                pid.clone(),
                create_time.clone(),
                purpose.clone(),
                call(
                    world,
                    "hermes_cli.process_identity:install_id",
                    Args::new([project_root.clone()]),
                )
                .await?,
                spawner_pid.clone(),
                spawner_create.clone(),
                call(world, "time:time", Args::default()).await?,
            ])
            .with("argv", text(""))
            .with(
                "boot_start",
                call(
                    world,
                    "hermes_cli.process_identity:_verified_boot_start",
                    Args::new([pid.clone(), create_time.clone()]),
                )
                .await?,
            )
            .with(
                "boot_id",
                call(
                    world,
                    "hermes_cli.process_identity:_live_boot_id",
                    Args::default(),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `hermes_cli.process_identity:_append_entry`
fn append_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let filelock = world
            .look_up("hermes_cli.active_sessions:_FileLock")
            .await?;
        let path = call(
            world,
            "hermes_cli.process_identity:_ledger_path",
            Args::default(),
        )
        .await?;
        let scope_1 = world
            .look_up("hermes_cli.process_identity:_LEDGER_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = call(world, "hermes_cli.process_identity:ExitStack", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let held = entered_5;
let mut done_6 = block(async {
world.call(&held, "enter_context", Args::new([world.call(&filelock, "__call__", Args::new([world.call(&path, "with_name", Args::new([op(world, Op::Add, &world.get(&path, "name").await?, &text(".lock")).await?])).await?]).with("timeout", world.look_up("hermes_cli.process_identity:_LEDGER_LOCK_TIMEOUT_S").await?)).await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_7) = &done_6 {
let error_7 = error_7.clone();
if takes(world, &error_7, &Val::tuple([world.name("builtins:RuntimeError")?, world.name("builtins:OSError")?])).await? {
done_6 = block(async {
if !(world.is_true(&world.look_up("hermes_cli.process_identity:_ledger_lock_warned").await?).await?) {
put_global(world, "hermes_cli.process_identity", "_ledger_lock_warned", Val::Bool(true)).await?;
world.call(&world.look_up("hermes_cli.process_identity:logger").await?, "warning", Args::new([text("spawn ledger lock unavailable (a stalled holder, or no file locks here); writing without it, so concurrent Hermes processes may drop each other's rows")])).await?;
}
world.call(&world.look_up("hermes_cli.process_identity:logger").await?, "debug", Args::new([text("spawn ledger lock unavailable")]).with("exc_info", error_7.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
match done_6? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let entries = { let first_8 = call(world, "hermes_cli.process_identity:_read_ledger_or_quarantine", Args::new([path.clone()])).await?;
if world.is_true(&first_8).await? { first_8 } else { list(vec![]) } };
let pruned = list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &entries).await?;
while let Some(thing_11) = each_10.next(world).await? {
let e = thing_11;
if !(world.is_instance(&world.call(&e, "get", Args::new([text("pid")])).await?, &world.name("builtins:int")?).await? && (!equal(world, &item(world, &e, &text("pid")).await?, &world.get(&entry, "pid").await?).await?) && world.is_true(&call(world, "hermes_cli.process_identity:entry_still_running", Args::new([e.clone()])).await?).await?) { continue; }
all_9.push(e.clone());
}
all_9 });
world.call(&pruned, "append", Args::new([call(world, "hermes_cli.process_identity:asdict", Args::new([entry.clone()])).await?])).await?;
let mut done_12 = block(async {
let mkdir_under_hermes_home = world.look_up("hermes_constants:mkdir_under_hermes_home").await?;
world.call(&mkdir_under_hermes_home, "__call__", Args::new([world.get(&path, "parent").await?])).await?;
call(world, "hermes_cli.process_identity:atomic_json_write", Args::new([path.clone(), pruned.clone()]).with("mode", Val::Int(384)).with("ensure_ascii", Val::Bool(true))).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
if let Err(error_13) = &done_12 {
let error_13 = error_13.clone();
if takes(world, &error_13, &world.name("builtins:OSError")?).await? {
done_12 = block(async {
world.call(&world.look_up("hermes_cli.process_identity:logger").await?, "debug", Args::new([text("spawn ledger write failed")]).with("exc_info", error_13.clone())).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
}
}
match done_12? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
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

/// `hermes_cli.process_identity:register_child`
fn register_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut pid = locals.take("pid");
        let purpose = locals.take("purpose");
        let project_root = locals.take("project_root");
        let mut done_1 = block(async {
            pid = call(world, "builtins:int", Args::new([pid.clone()])).await?;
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
        let child_create = if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            call(
                world,
                "hermes_cli.process_identity:_process_create_time",
                Args::new([pid.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if child_create.is_none() {
            return Ok(Val::Bool(false));
        }
        let entry = call(
            world,
            "hermes_cli.process_identity:_new_entry",
            Args::new([
                pid.clone(),
                child_create.clone(),
                purpose.clone(),
                project_root.clone(),
                call(world, "os:getpid", Args::default()).await?,
                call(
                    world,
                    "hermes_cli.process_identity:_process_create_time",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await?;
        world
            .set(
                &entry,
                "spawner_boot",
                call(
                    world,
                    "hermes_cli.process_identity:_verified_boot_start",
                    Args::new([
                        call(world, "os:getpid", Args::default()).await?,
                        world.get(&entry, "spawner_create").await?,
                    ]),
                )
                .await?,
            )
            .await?;
        let mut done_3 = block(async {
            let psutil = world.look_up("psutil").await?;
            world
                .set(
                    &entry,
                    "argv",
                    world
                        .call(
                            &text(" "),
                            "join",
                            Args::new([item(
                                world,
                                &world
                                    .call(
                                        &world
                                            .call(&psutil, "Process", Args::new([pid.clone()]))
                                            .await?,
                                        "cmdline",
                                        Args::default(),
                                    )
                                    .await?,
                                &slice(world, Val::None, Val::Int(10), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.process_identity:_append_entry",
            Args::new([entry.clone()]),
        )
        .await
    })
}

/// `hermes_cli.process_identity:ledger_entries`
fn ledger_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let all_installs = locals.take("all_installs");
        let verified_only = locals.take("verified_only");
        let want_install = call(
            world,
            "hermes_cli.process_identity:install_id",
            Args::new([project_root.clone()]),
        )
        .await?;
        let mut entries = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.process_identity:_LEDGER_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            entries = call(
                world,
                "hermes_cli.process_identity:_read_ledger_or_quarantine",
                Args::new([call(
                    world,
                    "hermes_cli.process_identity:_ledger_path",
                    Args::default(),
                )
                .await?]),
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
        if entries.is_none() {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &entries).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let e = thing_5;
                if !((world.is_true(&all_installs).await?
                    || (equal(
                        world,
                        &world.call(&e, "get", Args::new([text("install")])).await?,
                        &want_install,
                    )
                    .await?))
                    && world
                        .is_instance(
                            &world.call(&e, "get", Args::new([text("pid")])).await?,
                            &world.name("builtins:int")?,
                        )
                        .await?
                    && world
                        .is_true(&if world.is_true(&verified_only).await? {
                            Val::Bool(matches!(
                                call(
                                    world,
                                    "hermes_cli.process_identity:_pid_alive_matches",
                                    Args::new([
                                        item(world, &e, &text("pid")).await?,
                                        world
                                            .call(&e, "get", Args::new([text("create_time")]))
                                            .await?
                                    ])
                                    .with("strict", Val::Bool(true))
                                )
                                .await?,
                                Val::Bool(true)
                            ))
                        } else {
                            Val::Bool(!matches!(
                                call(
                                    world,
                                    "hermes_cli.process_identity:_pid_alive_matches",
                                    Args::new([
                                        item(world, &e, &text("pid")).await?,
                                        world
                                            .call(&e, "get", Args::new([text("create_time")]))
                                            .await?
                                    ])
                                    .with(
                                        "boot",
                                        call(
                                            world,
                                            "hermes_cli.process_identity:_entry_boot",
                                            Args::new([e.clone(), text("boot_start")])
                                        )
                                        .await?
                                    )
                                )
                                .await?,
                                Val::Bool(false)
                            ))
                        })
                        .await?)
                {
                    continue;
                }
                all_3.push(e.clone());
            }
            all_3
        }))
    })
}

/// `hermes_cli.process_identity:entry_still_running`
fn entry_still_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let pid = world.call(&entry, "get", Args::new([text("pid")])).await?;
        if !(world
            .is_instance(&pid, &world.name("builtins:int")?)
            .await?)
            || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(!matches!(
            call(
                world,
                "hermes_cli.process_identity:_pid_alive_matches",
                Args::new([
                    pid.clone(),
                    world
                        .call(&entry, "get", Args::new([text("create_time")]))
                        .await?
                ])
                .with(
                    "boot",
                    call(
                        world,
                        "hermes_cli.process_identity:_entry_boot",
                        Args::new([entry.clone(), text("boot_start")])
                    )
                    .await?
                )
            )
            .await?,
            Val::Bool(false)
        )))
    })
}

/// `hermes_cli.process_identity:spawner_is_dead`
fn spawner_is_dead(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let spawner_pid = world
            .call(&entry, "get", Args::new([text("spawner_pid")]))
            .await?;
        if !(world
            .is_instance(&spawner_pid, &world.name("builtins:int")?)
            .await?)
            || (ordered(world, &spawner_pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::None);
        }
        let boot = call(
            world,
            "hermes_cli.process_identity:_entry_boot",
            Args::new([entry.clone(), text("spawner_boot")]),
        )
        .await?;
        let alive = call(
            world,
            "hermes_cli.process_identity:_pid_alive_matches",
            Args::new([
                spawner_pid.clone(),
                world
                    .call(&entry, "get", Args::new([text("spawner_create")]))
                    .await?,
            ])
            .with("boot", boot.clone()),
        )
        .await?;
        Ok(if alive.is_none() {
            Val::None
        } else {
            Val::Bool(!world.is_true(&alive).await?)
        })
    })
}

/// `hermes_cli.process_identity:_terminate_then_kill`
fn terminate_then_kill(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let create_time = locals.take("create_time");
        let boot = locals.take("boot");
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            let proc = world
                .call(&psutil, "Process", Args::new([pid.clone()]))
                .await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.process_identity:_same_incarnation",
                        Args::new([proc.clone(), create_time.clone(), boot.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world.call(&proc, "terminate", Args::default()).await?;
            let mut done_2 = block(async {
                world
                    .call(
                        &proc,
                        "wait",
                        Args::default().with("timeout", Val::Float(2.0)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(
                    world,
                    &error_3,
                    &world.get(&psutil, "TimeoutExpired").await?,
                )
                .await?
                {
                    done_2 = block(async {
                        world.call(&proc, "kill", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.process_identity:logger").await?,
                            "debug",
                            Args::new([text("orphan terminate failed for pid %s"), pid.clone()])
                                .with("exc_info", error_4.clone()),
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

/// `hermes_cli.process_identity:_reparented_orphan`
fn reparented_orphan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let reap_min_age_seconds = world
                .look_up("hermes_cli.dashboard_procs:_REAP_MIN_AGE_SECONDS")
                .await?;
            let lock_owned_serve_pids = world
                .look_up("hermes_cli.dashboard_procs:_lock_owned_serve_pids")
                .await?;
            let process_ppid = world
                .look_up("hermes_cli.dashboard_procs:_process_ppid")
                .await?;
            if !contains(
                world,
                &Val::tuple([Val::Int(0), Val::Int(1)]),
                &world
                    .call(&process_ppid, "__call__", Args::new([pid.clone()]))
                    .await?,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            if contains(
                world,
                &{
                    let first_2 = world
                        .call(&lock_owned_serve_pids, "__call__", Args::default())
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::tuple([])
                    }
                },
                &pid,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let time = world.look_up("time").await?;
            let psutil = world.look_up("psutil").await?;
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Float(0.0),
                            op(
                                world,
                                Op::Sub,
                                &world.call(&time, "time", Args::default()).await?,
                                &world
                                    .call(
                                        &world
                                            .call(&psutil, "Process", Args::new([pid.clone()]))
                                            .await?,
                                        "create_time",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                    &reap_min_age_seconds,
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.process_identity:reap_orphaned_backend_owner`
fn reap_orphaned_backend_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut pid = locals.take("pid");
        let create_time = locals.take("create_time");
        let kill_fn = locals.take("kill_fn");
        let mut done_1 = block(async {
            pid = call(world, "builtins:int", Args::new([pid.clone()])).await?;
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
        if (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || (equal(
                world,
                &pid,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut entry = Val::None;
        let mut done_3 = block(async {
            entry = {
                let mut found_4 = None;
                let mut each_6 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.process_identity:ledger_entries",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                'search_5: while let Some(thing_7) = each_6.next(world).await? {
                    let e = thing_7;
                    if !((equal(
                        world,
                        &world.call(&e, "get", Args::new([text("pid")])).await?,
                        &pid,
                    )
                    .await?)
                        && (contains(
                            world,
                            &world
                                .look_up("hermes_cli.process_identity:_BACKEND_OWNER_PURPOSES")
                                .await?,
                            &world.call(&e, "get", Args::new([text("purpose")])).await?,
                        )
                        .await?)
                        && ((world
                            .call(&e, "get", Args::new([text("create_time")]))
                            .await?
                            .is_none())
                            || create_time.is_none()
                            || (ordered(
                                world,
                                &call(
                                    world,
                                    "builtins:abs",
                                    Args::new([op(
                                        world,
                                        Op::Sub,
                                        &call(
                                            world,
                                            "builtins:float",
                                            Args::new([
                                                item(world, &e, &text("create_time")).await?
                                            ]),
                                        )
                                        .await?,
                                        &call(
                                            world,
                                            "builtins:float",
                                            Args::new([create_time.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                                &Val::Float(2.0),
                                std::cmp::Ordering::is_lt,
                            )
                            .await?)))
                    {
                        continue;
                    }
                    found_4 = Some(e.clone());
                    break 'search_5;
                }
                match found_4 {
                    Some(found_4) => found_4,
                    None => Val::None,
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_3 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if entry.is_none() {
            return Ok(Val::None);
        }
        if (!matches!(
            call(
                world,
                "hermes_cli.process_identity:spawner_is_dead",
                Args::new([entry.clone()])
            )
            .await?,
            Val::Bool(true)
        )) && !((world
            .call(&entry, "get", Args::new([text("spawner_pid")]))
            .await?
            .is_none())
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.process_identity:_reparented_orphan",
                        Args::new([pid.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut done_9 = block(async {
            if !kill_fn.is_none() {
                world
                    .call(&kill_fn, "__call__", Args::new([pid.clone()]))
                    .await?;
            } else if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.process_identity:_terminate_then_kill",
                        Args::new([
                            pid.clone(),
                            world
                                .call(&entry, "get", Args::new([text("create_time")]))
                                .await?,
                            call(
                                world,
                                "hermes_cli.process_identity:_entry_boot",
                                Args::new([entry.clone(), text("boot_start")]),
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                done_9 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.process_identity:logger").await?,
                            "debug",
                            Args::new([text("backend owner reap failed for %s"), entry.clone()])
                                .with("exc_info", error_10.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.look_up("hermes_cli.process_identity:logger").await?,
                "info",
                Args::new([
                    text("reaped orphaned %s backend owner pid %s"),
                    world
                        .call(&entry, "get", Args::new([text("purpose")]))
                        .await?,
                    pid.clone(),
                ]),
            )
            .await?;
        Ok(pid.clone())
    })
}

/// `hermes_cli.process_identity:reap_orphaned_mcp_helpers`
fn reap_orphaned_mcp_helpers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let kill_fn = locals.take("kill_fn");
        let reaped = list(vec![]);
        let mut entries = Val::None;
        let mut done_1 = block(async {
            entries = call(
                world,
                "hermes_cli.process_identity:ledger_entries",
                Args::default().with("project_root", project_root.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(reaped.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let own_pid = call(world, "os:getpid", Args::default()).await?;
        let mut pid = Val::None;
        let mut psutil = Val::None;
        let mut proc = Val::None;
        let mut each_3 = Each::of(world, &entries).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let entry = thing_4;
            let mut done_5 = block(async {
                pid = world.call(&entry, "get", Args::new([text("pid")])).await?;
                if (!equal(
                    world,
                    &world
                        .call(&entry, "get", Args::new([text("purpose")]))
                        .await?,
                    &text("mcp-helper"),
                )
                .await?)
                    || !(world
                        .is_instance(&pid, &world.name("builtins:int")?)
                        .await?)
                    || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                    || (equal(world, &pid, &own_pid).await?)
                {
                    return Ok(Flow::Continue);
                }
                if !matches!(
                    call(
                        world,
                        "hermes_cli.process_identity:spawner_is_dead",
                        Args::new([entry.clone()])
                    )
                    .await?,
                    Val::Bool(true)
                ) {
                    return Ok(Flow::Continue);
                }
                if !kill_fn.is_none() {
                    world
                        .call(&kill_fn, "__call__", Args::new([pid.clone()]))
                        .await?;
                } else {
                    psutil = world.look_up("psutil").await?;
                    proc = world
                        .call(&psutil, "Process", Args::new([pid.clone()]))
                        .await?;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.process_identity:_same_incarnation",
                                Args::new([
                                    proc.clone(),
                                    world
                                        .call(&entry, "get", Args::new([text("create_time")]))
                                        .await?,
                                    call(
                                        world,
                                        "hermes_cli.process_identity:_entry_boot",
                                        Args::new([entry.clone(), text("boot_start")]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        return Ok(Flow::Continue);
                    }
                    if world
                        .is_true(
                            &world
                                .look_up("hermes_cli.process_identity:_IS_WINDOWS")
                                .await?,
                        )
                        .await?
                    {
                        call(
                            world,
                            "hermes_cli.process_identity:_kill_process_tree_windows",
                            Args::new([proc.clone()]),
                        )
                        .await?;
                    } else {
                        world.call(&proc, "terminate", Args::default()).await?;
                        let mut done_6 = block(async {
                            world
                                .call(
                                    &proc,
                                    "wait",
                                    Args::default().with("timeout", Val::Float(2.0)),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_7) = &done_6 {
                            let error_7 = error_7.clone();
                            if takes(
                                world,
                                &error_7,
                                &world.get(&psutil, "TimeoutExpired").await?,
                            )
                            .await?
                            {
                                done_6 = block(async {
                                    world.call(&proc, "kill", Args::default()).await?;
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
                }
                world
                    .call(&reaped, "append", Args::new([pid.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_5 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.process_identity:logger").await?,
                                "debug",
                                Args::new([
                                    text("mcp-helper orphan reap failed for %s"),
                                    entry.clone(),
                                ])
                                .with("exc_info", error_8.clone()),
                            )
                            .await?;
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
        }
        if world.is_true(&reaped).await? {
            world
                .call(
                    &world.look_up("hermes_cli.process_identity:logger").await?,
                    "info",
                    Args::new([
                        text("reaped %d orphaned stdio MCP helper(s): %s"),
                        call(world, "builtins:len", Args::new([reaped.clone()])).await?,
                        reaped.clone(),
                    ]),
                )
                .await?;
        }
        Ok(reaped.clone())
    })
}

/// `hermes_cli.process_identity:_kill_process_tree_windows`
fn kill_process_tree_windows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let psutil = world.look_up("psutil").await?;
        let mut descendants = Val::None;
        let mut done_1 = block(async {
            descendants = world
                .call(
                    &proc,
                    "children",
                    Args::default().with("recursive", Val::Bool(true)),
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
                    world.get(&psutil, "NoSuchProcess").await?,
                    world.get(&psutil, "AccessDenied").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    descendants = list(vec![]);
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
        let mut each_3 = Each::of(world, &descendants).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let child = thing_4;
            let mut done_5 = block(async {
                world.call(&child, "terminate", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let mut done_7 = block(async {
            world.call(&proc, "terminate", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_7 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut alive = Val::None;
        let mut done_9 = block(async {
            let [part_10, part_11] = unpack(
                world,
                &world
                    .call(
                        &psutil,
                        "wait_procs",
                        Args::new([
                            op(world, Op::Add, &descendants, &list(vec![proc.clone()])).await?
                        ])
                        .with("timeout", Val::Float(2.0)),
                    )
                    .await?,
            )
            .await?;
            let _unused = part_10;
            alive = part_11;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_9 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                done_9 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_13 = Each::of(world, &alive).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let survivor = thing_14;
            let mut done_15 = block(async {
                world.call(&survivor, "kill", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_16) = &done_15 {
                let error_16 = error_16.clone();
                if takes(world, &error_16, &world.name("builtins:Exception")?).await? {
                    done_15 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_15? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:attach_self_to_kill_on_close_job`
fn attach_self_to_kill_on_close_job(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli.process_identity:_IS_WINDOWS")
                    .await?,
            )
            .await?)
            || (!world
                .look_up("hermes_cli.process_identity:_JOB_HANDLE")
                .await?
                .is_none())
        {
            return Ok(Val::Bool(
                !world
                    .look_up("hermes_cli.process_identity:_JOB_HANDLE")
                    .await?
                    .is_none(),
            ));
        }
        let mut done_1 = block(async {
            let ctypes = world.look_up("ctypes").await?;
            let wintypes = world.look_up("ctypes.wintypes").await?;
            let new_kill_on_close_job = world
                .look_up("hermes_cli.update_lock:new_kill_on_close_job")
                .await?;
            let kernel32 = world
                .call(
                    &ctypes,
                    "WinDLL",
                    Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
                )
                .await?;
            let new_2 = world.get(&wintypes, "HANDLE").await?;
            world
                .set(
                    &world.get(&kernel32, "GetCurrentProcess").await?,
                    "restype",
                    new_2,
                )
                .await?;
            let new_3 = list(vec![
                world.get(&wintypes, "HANDLE").await?,
                world.get(&wintypes, "HANDLE").await?,
            ]);
            world
                .set(
                    &world.get(&kernel32, "AssignProcessToJobObject").await?,
                    "argtypes",
                    new_3,
                )
                .await?;
            let new_4 = world.get(&wintypes, "BOOL").await?;
            world
                .set(
                    &world.get(&kernel32, "AssignProcessToJobObject").await?,
                    "restype",
                    new_4,
                )
                .await?;
            let new_5 = list(vec![world.get(&wintypes, "HANDLE").await?]);
            world
                .set(
                    &world.get(&kernel32, "CloseHandle").await?,
                    "argtypes",
                    new_5,
                )
                .await?;
            let job = world
                .call(
                    &new_kill_on_close_job,
                    "__call__",
                    Args::new([op(world, Op::Or, &Val::Int(2048), &Val::Int(4096)).await?]),
                )
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &kernel32,
                            "AssignProcessToJobObject",
                            Args::new([
                                job.clone(),
                                world
                                    .call(&kernel32, "GetCurrentProcess", Args::default())
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.look_up("hermes_cli.process_identity:logger").await?,
                        "debug",
                        Args::new([
                            text("job object self-attach refused: winerror %s"),
                            world
                                .call(&ctypes, "get_last_error", Args::default())
                                .await?,
                        ]),
                    )
                    .await?;
                world
                    .call(&kernel32, "CloseHandle", Args::new([job.clone()]))
                    .await?;
                return Ok(Flow::Return(Val::Bool(false)));
            }
            put_global(
                world,
                "hermes_cli.process_identity",
                "_JOB_HANDLE",
                job.clone(),
            )
            .await?;
            world
                .call(
                    &world.look_up("hermes_cli.process_identity:logger").await?,
                    "debug",
                    Args::new([text("attached to kill-on-close job object")]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.process_identity:logger").await?,
                            "debug",
                            Args::new([text("job object self-attach failed")])
                                .with("exc_info", error_6.clone()),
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

/// `hermes_cli.process_identity:_owned_children_job`
fn owned_children_job(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("hermes_cli.process_identity:_OWNED_JOB_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .look_up("hermes_cli.process_identity:_OWNED_JOB_HANDLE")
                .await?
                .is_none()
            {
                let new_kill_on_close_job = world
                    .look_up("hermes_cli.update_lock:new_kill_on_close_job")
                    .await?;
                put_global(
                    world,
                    "hermes_cli.process_identity",
                    "_OWNED_JOB_HANDLE",
                    world
                        .call(
                            &new_kill_on_close_job,
                            "__call__",
                            Args::new([Val::Int(2048)]),
                        )
                        .await?,
                )
                .await?;
            }
            return Ok(Flow::Return(
                world
                    .look_up("hermes_cli.process_identity:_OWNED_JOB_HANDLE")
                    .await?,
            ));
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

/// `hermes_cli.process_identity:_spawn_owned_windows`
fn spawn_owned_windows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let popen_kwargs = locals.take("popen_kwargs");
        let create_suspended = world
            .look_up("hermes_cli.update_lock:CREATE_SUSPENDED")
            .await?;
        let flags = op(
            world,
            Op::Or,
            &op(
                world,
                Op::And,
                &world
                    .call(
                        &popen_kwargs,
                        "pop",
                        Args::new([text("creationflags"), Val::Int(0)]),
                    )
                    .await?,
                &inverted(
                    &world
                        .look_up("hermes_cli.process_identity:_CREATE_BREAKAWAY_FROM_JOB")
                        .await?,
                )?,
            )
            .await?,
            &create_suspended,
        )
        .await?;
        let proc = call(
            world,
            "subprocess:Popen",
            Args::new([argv.clone()])
                .with("creationflags", flags.clone())
                .all_named(&popen_kwargs, world)
                .await?,
        )
        .await?;
        call(
            world,
            "hermes_cli.process_identity:_bind_owned_child",
            Args::new([proc.clone()]),
        )
        .await?;
        Ok(proc.clone())
    })
}

/// `hermes_cli.process_identity:_bind_owned_child`
fn bind_owned_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let assign_to_job = world
            .look_up("hermes_cli.update_lock:assign_to_job")
            .await?;
        let resume_suspended_child = world
            .look_up("hermes_cli.update_lock:resume_suspended_child")
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &assign_to_job,
                    "__call__",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.process_identity:_owned_children_job",
                            Args::default(),
                        )
                        .await?,
                        proc.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.process_identity:logger").await?,
                            "debug",
                            Args::new([
                                text("owned child %s not bound to the owned-children job: %s"),
                                world.get(&proc, "pid").await?,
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
        world
            .call(
                &resume_suspended_child,
                "__call__",
                Args::new([proc.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:_spawn_supervisor`
fn spawn_supervisor(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut proc = Val::None;
        let mut done_1 = block(async {
            proc = call(
                world,
                "subprocess:Popen",
                Args::new([list(vec![
                    world
                        .look_up("hermes_cli.process_identity:_POSIX_SH")
                        .await?,
                    call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .look_up("hermes_cli.process_identity:_SUPERVISOR_SCRIPT")
                            .await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:str",
                        Args::new([call(world, "os:getpgid", Args::new([Val::Int(0)])).await?]),
                    )
                    .await?,
                ])])
                .with("stdin", world.look_up("subprocess:PIPE").await?)
                .with("stdout", world.look_up("subprocess:DEVNULL").await?)
                .with("stderr", world.look_up("subprocess:DEVNULL").await?)
                .with("start_new_session", Val::Bool(true))
                .with("close_fds", Val::Bool(true))
                .with("text", Val::Bool(true))
                .with("encoding", text("utf-8")),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.process_identity:logger").await?,
                            "debug",
                            Args::new([text("Could not start the owner-death supervisor")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        call(
            world,
            "hermes_cli.process_identity:_watch_supervisor",
            Args::new([proc.clone()]),
        )
        .await?;
        Ok(proc.clone())
    })
}

/// `hermes_cli.process_identity:_watch_supervisor`
fn watch_supervisor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.shared("proc");
        let started = Shared::of(call(world, "time:monotonic", Args::default()).await?);
        let young_restart = Shared::of(
            world
                .look_up("hermes_cli.process_identity:_starting_young_restart")
                .await?,
        );
        let wait_then_restart = world.closure(
            "hermes_cli.process_identity:_watch_supervisor.<locals>.wait_then_restart",
            &[],
            watch_supervisor_wait_then_restart,
            vec![],
            &[
                ("proc", &proc),
                ("started", &started),
                ("young_restart", &young_restart),
            ],
        );
        let mut done_1 = block(async {
            world
                .call(
                    &call(
                        world,
                        "threading:Thread",
                        Args::default()
                            .with("target", wait_then_restart.clone())
                            .with("name", text("owner-death-supervisor-waiter"))
                            .with("daemon", Val::Bool(true)),
                    )
                    .await?,
                    "start",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.process_identity:logger").await?,
                            "debug",
                            Args::new([text(
                                "Could not start the owner-death supervisor's waiter",
                            )])
                            .with("exc_info", error_2.clone()),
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

/// `hermes_cli.process_identity:_watch_supervisor.<locals>.wait_then_restart`
fn watch_supervisor_wait_then_restart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.shared("proc");
        let started = locals.shared("started");
        let young_restart = locals.shared("young_restart");
        world.call(&proc.get(), "wait", Args::default()).await?;
        let scope_1 = world
            .look_up("hermes_cli.process_identity:_supervisor_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if (!world.look_up("hermes_cli.process_identity:_supervisor").await?.is_none()) && (!is_same(&world.look_up("hermes_cli.process_identity:_supervisor").await?, &proc.get())) {
return Ok(Flow::Return(Val::None));
}
put_global(world, "hermes_cli.process_identity", "_supervisor", Val::None).await?;
call(world, "hermes_cli.process_identity:_prune_dead_supervised_pgids", Args::default()).await?;
if !(world.is_true(&world.look_up("hermes_cli.process_identity:_supervised_pgids").await?).await?) {
return Ok(Flow::Return(Val::None));
}
let old_enough = Val::Bool(ordered(world, &op(world, Op::Sub, &call(world, "time:monotonic", Args::default()).await?, &started.get()).await?, &world.look_up("hermes_cli.process_identity:_SUPERVISOR_RESTART_MIN_UPTIME_S").await?, std::cmp::Ordering::is_ge).await?);
let young_signal = Val::Bool(!world.is_true(&old_enough).await? && (ordered(world, &world.get(&proc.get(), "returncode").await?, &Val::Int(0), std::cmp::Ordering::is_lt).await?) && !world.is_true(&young_restart.get()).await?);
let restart = { let first_3 = old_enough.clone();
if world.is_true(&first_3).await? { first_3 } else { young_signal.clone() } };
world.call(&world.look_up("hermes_cli.process_identity:logger").await?, "warning", Args::new([text("owner-death supervisor exited (status %s) with %d process group(s) registered; %s"), world.get(&proc.get(), "returncode").await?, call(world, "builtins:len", Args::new([world.look_up("hermes_cli.process_identity:_supervised_pgids").await?])).await?, if world.is_true(&restart).await? { text("restarting it") } else { text("it could not stay up, retrying at the next registration") }])).await?;
if world.is_true(&restart).await? {
put_global(world, "hermes_cli.process_identity", "_starting_young_restart", young_signal.clone()).await?;
let done_4 = block(async {
call(world, "hermes_cli.process_identity:_start_supervisor_locked", Args::default()).await?;
Ok(Flow::Next)
}).await;
let end_5 = block(async {
put_global(world, "hermes_cli.process_identity", "_starting_young_restart", Val::Bool(false)).await?;
Ok(Flow::Next)
}).await?;
match end_5 {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
match done_4? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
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

/// `hermes_cli.process_identity:_release_when_idle_locked`
fn release_when_idle_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.shared("proc");
        call(
            world,
            "hermes_cli.process_identity:_cancel_idle_release_locked",
            Args::default(),
        )
        .await?;
        if ordered(
            world,
            &world
                .look_up("hermes_cli.process_identity:_SUPERVISOR_IDLE_EXIT_S")
                .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            call(
                world,
                "hermes_cli.process_identity:_close_idle_supervisor_locked",
                Args::new([proc.get()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let release = world.closure(
            "hermes_cli.process_identity:_release_when_idle_locked.<locals>.release",
            &[],
            release_when_idle_locked_release,
            vec![],
            &[("proc", &proc)],
        );
        let mut done_1 = block(async {
            put_global(
                world,
                "hermes_cli.process_identity",
                "_idle_release",
                call(
                    world,
                    "threading:Timer",
                    Args::new([
                        world
                            .look_up("hermes_cli.process_identity:_SUPERVISOR_IDLE_EXIT_S")
                            .await?,
                        release.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            let new_2 = Val::Bool(true);
            world
                .set(
                    &world
                        .look_up("hermes_cli.process_identity:_idle_release")
                        .await?,
                    "daemon",
                    new_2,
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("hermes_cli.process_identity:_idle_release")
                        .await?,
                    "start",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:RuntimeError")?).await? {
                done_1 = block(async {
                    put_global(
                        world,
                        "hermes_cli.process_identity",
                        "_idle_release",
                        Val::None,
                    )
                    .await?;
                    world
                        .call(
                            &world.look_up("hermes_cli.process_identity:logger").await?,
                            "debug",
                            Args::new([text(
                                "Could not start the supervisor idle timer; releasing it now",
                            )])
                            .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    call(
                        world,
                        "hermes_cli.process_identity:_close_idle_supervisor_locked",
                        Args::new([proc.get()]),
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

/// `hermes_cli.process_identity:_release_when_idle_locked.<locals>.release`
fn release_when_idle_locked_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.shared("proc");
        let scope_1 = world
            .look_up("hermes_cli.process_identity:_supervisor_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "hermes_cli.process_identity:_close_idle_supervisor_locked",
                Args::new([proc.get()]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:_close_idle_supervisor_locked`
fn close_idle_supervisor_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        if (!is_same(
            &world
                .look_up("hermes_cli.process_identity:_supervisor")
                .await?,
            &proc,
        )) || world
            .is_true(
                &world
                    .look_up("hermes_cli.process_identity:_supervised_pgids")
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "hermes_cli.process_identity:suppress",
            Args::new([
                world.name("builtins:BrokenPipeError")?,
                world.name("builtins:ValueError")?,
                world.name("builtins:OSError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&world.get(&proc, "stdin").await?, "close", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        put_global(
            world,
            "hermes_cli.process_identity",
            "_supervisor",
            Val::None,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:_cancel_idle_release_locked`
fn cancel_idle_release_locked(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !world
            .look_up("hermes_cli.process_identity:_idle_release")
            .await?
            .is_none()
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.process_identity:_idle_release")
                        .await?,
                    "cancel",
                    Args::default(),
                )
                .await?;
            put_global(
                world,
                "hermes_cli.process_identity",
                "_idle_release",
                Val::None,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:_start_supervisor_locked`
fn start_supervisor_locked(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value_1 = call(
            world,
            "hermes_cli.process_identity:_spawn_supervisor",
            Args::default(),
        )
        .await?;
        let proc = value_1.clone();
        put_global(
            world,
            "hermes_cli.process_identity",
            "_supervisor",
            value_1.clone(),
        )
        .await?;
        if proc.is_none() {
            return Ok(Val::None);
        }
        let mut done_2 = block(async {
            world
                .call(
                    &world.get(&proc, "stdin").await?,
                    "write",
                    Args::new([world
                        .call(
                            &text(""),
                            "join",
                            Args::new([list({
                                let mut all_3 = Vec::new();
                                let mut each_4 = Each::of(
                                    world,
                                    &world
                                        .look_up("hermes_cli.process_identity:_supervised_pgids")
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let pgid = thing_5;
                                    all_3.push({
                                        let mut shown_6 = String::new();
                                        shown_6.push_str("register ");
                                        shown_6 += &shown(world, &pgid, ' ', "").await?;
                                        shown_6.push_str("\n");
                                        Val::from(shown_6)
                                    });
                                }
                                all_3
                            })]),
                        )
                        .await?]),
                )
                .await?;
            world
                .call(&world.get(&proc, "stdin").await?, "flush", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_2 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.name("builtins:BrokenPipeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    put_global(
                        world,
                        "hermes_cli.process_identity",
                        "_supervisor",
                        Val::None,
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(proc.clone())
    })
}

/// `hermes_cli.process_identity:is_owner_death_supervisor`
fn is_owner_death_supervisor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([item(
                        world,
                        &argv,
                        &slice(world, Val::Int(1), Val::Int(2), Val::None).await?,
                    )
                    .await?]),
                )
                .await?,
                &list(vec![
                    call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .look_up("hermes_cli.process_identity:_SUPERVISOR_SCRIPT")
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.process_identity:_prune_dead_supervised_pgids`
fn prune_dead_supervised_pgids(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stale = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([world
                    .look_up("hermes_cli.process_identity:_supervised_pgids")
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pgid = thing_2;
            let mut done_3 = block(async {
                call(world, "os:killpg", Args::new([pgid.clone(), Val::Int(0)])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ProcessLookupError")?).await? {
                    done_3 = block(async {
                        world.call(&stale, "add", Args::new([pgid.clone()])).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:PermissionError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        world
            .call(
                &world
                    .look_up("hermes_cli.process_identity:_supervised_pgids")
                    .await?,
                "difference_update",
                Args::new([stale.clone()]),
            )
            .await?;
        Ok(stale.clone())
    })
}

/// `hermes_cli.process_identity:own_process_groups`
fn own_process_groups(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pgids = locals.take("pgids");
        call(
            world,
            "hermes_cli.process_identity:_update_supervised_pgids",
            Args::new([text("register"), pgids.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:release_process_groups`
fn release_process_groups(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pgids = locals.take("pgids");
        call(
            world,
            "hermes_cli.process_identity:_update_supervised_pgids",
            Args::new([text("unregister"), pgids.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.process_identity:release_process_group_once_empty`
fn release_process_group_once_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pgid = locals.take("pgid");
        let proc = locals.take("proc");
        let timeout = locals.take("timeout");
        if !equal(world, &world.look_up("os:name").await?, &text("posix")).await? {
            return Ok(Val::Bool(false));
        }
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        loop {
            if !proc.is_none() {
                let mut done_1 = block(async {
                    world.call(&proc, "poll", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                        done_1 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_1? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => continue,
                }
            }
            let mut done_3 = block(async {
                call(world, "os:killpg", Args::new([pgid.clone(), Val::Int(0)])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ProcessLookupError")?).await? {
                    done_3 = block(async {
                        call(
                            world,
                            "hermes_cli.process_identity:release_process_groups",
                            Args::new([list(vec![pgid.clone()])]),
                        )
                        .await?;
                        return Ok(Flow::Return(Val::Bool(true)));
                    })
                    .await;
                } else if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            if ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
            call(world, "time:sleep", Args::new([Val::Float(0.05)])).await?;
        }
    })
}

/// `hermes_cli.process_identity:stop_owned_group_survivors`
fn stop_owned_group_survivors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pgid = locals.take("pgid");
        let proc = locals.take("proc");
        let grace = locals.take("grace");
        if !equal(world, &world.look_up("os:name").await?, &text("posix")).await? {
            return Ok(Val::Bool(false));
        }
        let mut owned = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.process_identity:_supervisor_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            owned = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("hermes_cli.process_identity:_supervised_pgids")
                        .await?,
                    &pgid,
                )
                .await?,
            );
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&owned).await? {
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([world.look_up("signal:SIGTERM").await?, grace.clone()]),
                    Val::tuple([world.look_up("signal:SIGKILL").await?, Val::Float(1.0)]),
                ]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let sig = part_5;
                let wait = part_6;
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.process_identity:release_process_group_once_empty",
                            Args::new([pgid.clone()])
                                .with("proc", proc.clone())
                                .with("timeout", Val::Int(0)),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Val::Bool(true));
                }
                let mut done_7 = block(async {
                    call(world, "os:killpg", Args::new([pgid.clone(), sig.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_7 {
                    let error_8 = error_8.clone();
                    if takes(world, &error_8, &world.name("builtins:ProcessLookupError")?).await? {
                        done_7 = block(async { Ok(Flow::Next) }).await;
                    } else if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                        done_7 = block(async {
                            return Ok(Flow::Return(Val::Bool(false)));
                        })
                        .await;
                    }
                }
                match done_7? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.process_identity:release_process_group_once_empty",
                            Args::new([pgid.clone()])
                                .with("proc", proc.clone())
                                .with("timeout", wait.clone()),
                        )
                        .await?,
                    )
                    .await?
                {
                    return Ok(Val::Bool(true));
                }
            }
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.process_identity:release_process_group_once_empty",
            Args::new([pgid.clone()])
                .with("proc", proc.clone())
                .with("timeout", Val::Int(0)),
        )
        .await
    })
}

/// `hermes_cli.process_identity:spawn_owned`
fn spawn_owned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let purpose = locals.take("purpose");
        let popen_kwargs = locals.take("popen_kwargs");
        if !equal(world, &world.look_up("os:name").await?, &text("posix")).await? {
            return call(
                world,
                "hermes_cli.process_identity:_spawn_owned_windows",
                Args::new([argv.clone(), popen_kwargs.clone()]),
            )
            .await;
        }
        let proc = call(
            world,
            "subprocess:Popen",
            Args::new([argv.clone()])
                .with("start_new_session", Val::Bool(true))
                .all_named(&popen_kwargs, world)
                .await?,
        )
        .await?;
        call(
            world,
            "hermes_cli.process_identity:own_process_groups",
            Args::new([list(vec![world.get(&proc, "pid").await?])]),
        )
        .await?;
        call(
            world,
            "hermes_cli.process_identity:register_child",
            Args::new([world.get(&proc, "pid").await?, purpose.clone()]),
        )
        .await?;
        Ok(proc.clone())
    })
}

/// `hermes_cli.process_identity:_update_supervised_pgids`
fn update_supervised_pgids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let pgids = locals.take("pgids");
        if !equal(world, &world.look_up("os:name").await?, &text("posix")).await? {
            return Ok(Val::None);
        }
        let wanted = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &pgids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let pgid = thing_3;
                all_1.push(call(world, "builtins:int", Args::new([pgid.clone()])).await?);
            }
            all_1
        })
        .await?;
        if !world.is_true(&wanted).await? {
            return Ok(Val::None);
        }
        let scope_4 = world
            .look_up("hermes_cli.process_identity:_supervisor_lock")
            .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            if equal(world, &verb, &text("register")).await? {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.process_identity:_supervised_pgids")
                            .await?,
                        "update",
                        Args::new([wanted.clone()]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.process_identity:_supervised_pgids")
                            .await?,
                        "difference_update",
                        Args::new([wanted.clone()]),
                    )
                    .await?;
            }
            let stale = call(
                world,
                "hermes_cli.process_identity:_prune_dead_supervised_pgids",
                Args::default(),
            )
            .await?;
            let proc = world
                .look_up("hermes_cli.process_identity:_supervisor")
                .await?;
            if proc.is_none() || (!world.call(&proc, "poll", Args::default()).await?.is_none()) {
                if !(world
                    .is_true(
                        &world
                            .look_up("hermes_cli.process_identity:_supervised_pgids")
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::None));
                }
                call(
                    world,
                    "hermes_cli.process_identity:_start_supervisor_locked",
                    Args::default(),
                )
                .await?;
                return Ok(Flow::Return(Val::None));
            }
            if world
                .is_true(
                    &world
                        .look_up("hermes_cli.process_identity:_supervised_pgids")
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.process_identity:_cancel_idle_release_locked",
                    Args::default(),
                )
                .await?;
            }
            let mut payload = world
                .call(
                    &text(""),
                    "join",
                    Args::new([list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &wanted).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let pgid = thing_8;
                            all_6.push({
                                let mut shown_9 = String::new();
                                shown_9 += &shown(world, &verb, ' ', "").await?;
                                shown_9.push_str(" ");
                                shown_9 += &shown(world, &pgid, ' ', "").await?;
                                shown_9.push_str("\n");
                                Val::from(shown_9)
                            });
                        }
                        all_6
                    })]),
                )
                .await?;
            payload = change(
                world,
                Op::Add,
                &payload,
                &world
                    .call(
                        &text(""),
                        "join",
                        Args::new([list({
                            let mut all_10 = Vec::new();
                            let mut each_11 = Each::of(world, &stale).await?;
                            while let Some(thing_12) = each_11.next(world).await? {
                                let pgid = thing_12;
                                all_10.push({
                                    let mut shown_13 = String::new();
                                    shown_13.push_str("unregister ");
                                    shown_13 += &shown(world, &pgid, ' ', "").await?;
                                    shown_13.push_str("\n");
                                    Val::from(shown_13)
                                });
                            }
                            all_10
                        })]),
                    )
                    .await?,
            )
            .await?;
            let mut done_14 = block(async {
                world
                    .call(
                        &world.get(&proc, "stdin").await?,
                        "write",
                        Args::new([payload.clone()]),
                    )
                    .await?;
                world
                    .call(&world.get(&proc, "stdin").await?, "flush", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_14 {
                let error_15 = error_15.clone();
                if takes(
                    world,
                    &error_15,
                    &Val::tuple([
                        world.name("builtins:BrokenPipeError")?,
                        world.name("builtins:ValueError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_14 = block(async {
                        put_global(
                            world,
                            "hermes_cli.process_identity",
                            "_supervisor",
                            Val::None,
                        )
                        .await?;
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_14? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if !(world
                .is_true(
                    &world
                        .look_up("hermes_cli.process_identity:_supervised_pgids")
                        .await?,
                )
                .await?)
            {
                call(
                    world,
                    "hermes_cli.process_identity:_release_when_idle_locked",
                    Args::new([proc.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.process_identity:install_id", install_id),
    code!("hermes_cli.process_identity:process_birth", process_birth),
    code!("hermes_cli.process_identity:worker_birth", worker_birth),
    code!("hermes_cli.process_identity:boot_start", boot_start),
    code!(
        "hermes_cli.process_identity:_process_create_time",
        process_create_time
    ),
    code!("hermes_cli.process_identity:_live_boot_id", live_boot_id),
    code!("hermes_cli.process_identity:_entry_boot", entry_boot),
    code!(
        "hermes_cli.process_identity:_verified_boot_start",
        verified_boot_start
    ),
    code!(
        "hermes_cli.process_identity:build_spawn_tag",
        build_spawn_tag
    ),
    code!("hermes_cli.process_identity:spawn_env", spawn_env),
    code!(
        "hermes_cli.process_identity:parse_spawn_tag",
        parse_spawn_tag
    ),
    code!(
        "hermes_cli.process_identity:spawned_by_this_process",
        spawned_by_this_process
    ),
    code!("hermes_cli.process_identity:_ledger_path", ledger_path),
    code!("hermes_cli.process_identity:_read_ledger", read_ledger),
    code!(
        "hermes_cli.process_identity:_read_ledger_or_quarantine",
        read_ledger_or_quarantine
    ),
    code!(
        "hermes_cli.process_identity:_same_incarnation",
        same_incarnation
    ),
    code!(
        "hermes_cli.process_identity:_pid_alive_matches",
        pid_alive_matches
    ),
    code!("hermes_cli.process_identity:register_self", register_self),
    code!(
        "hermes_cli.process_identity:is_desktop_owned_backend",
        is_desktop_owned_backend
    ),
    code!(
        "hermes_cli.process_identity:serving_local_desktop",
        serving_local_desktop
    ),
    code!(
        "hermes_cli.process_identity:serves_local_desktop_now",
        serves_local_desktop_now
    ),
    code!(
        "hermes_cli.process_identity:local_desktop_client",
        local_desktop_client
    ),
    code!(
        "hermes_cli.process_identity:_desktop_spawner_identity",
        desktop_spawner_identity
    ),
    code!("hermes_cli.process_identity:_new_entry", new_entry),
    code!("hermes_cli.process_identity:_append_entry", append_entry),
    code!("hermes_cli.process_identity:register_child", register_child),
    code!("hermes_cli.process_identity:ledger_entries", ledger_entries),
    code!(
        "hermes_cli.process_identity:entry_still_running",
        entry_still_running
    ),
    code!(
        "hermes_cli.process_identity:spawner_is_dead",
        spawner_is_dead
    ),
    code!(
        "hermes_cli.process_identity:_terminate_then_kill",
        terminate_then_kill
    ),
    code!(
        "hermes_cli.process_identity:_reparented_orphan",
        reparented_orphan
    ),
    code!(
        "hermes_cli.process_identity:reap_orphaned_backend_owner",
        reap_orphaned_backend_owner
    ),
    code!(
        "hermes_cli.process_identity:reap_orphaned_mcp_helpers",
        reap_orphaned_mcp_helpers
    ),
    code!(
        "hermes_cli.process_identity:_kill_process_tree_windows",
        kill_process_tree_windows
    ),
    code!(
        "hermes_cli.process_identity:attach_self_to_kill_on_close_job",
        attach_self_to_kill_on_close_job
    ),
    code!(
        "hermes_cli.process_identity:_owned_children_job",
        owned_children_job
    ),
    code!(
        "hermes_cli.process_identity:_spawn_owned_windows",
        spawn_owned_windows
    ),
    code!(
        "hermes_cli.process_identity:_bind_owned_child",
        bind_owned_child
    ),
    code!(
        "hermes_cli.process_identity:_spawn_supervisor",
        spawn_supervisor
    ),
    code!(
        "hermes_cli.process_identity:_watch_supervisor",
        watch_supervisor
    ),
    code!(
        "hermes_cli.process_identity:_release_when_idle_locked",
        release_when_idle_locked
    ),
    code!(
        "hermes_cli.process_identity:_close_idle_supervisor_locked",
        close_idle_supervisor_locked
    ),
    code!(
        "hermes_cli.process_identity:_cancel_idle_release_locked",
        cancel_idle_release_locked
    ),
    code!(
        "hermes_cli.process_identity:_start_supervisor_locked",
        start_supervisor_locked
    ),
    code!(
        "hermes_cli.process_identity:is_owner_death_supervisor",
        is_owner_death_supervisor
    ),
    code!(
        "hermes_cli.process_identity:_prune_dead_supervised_pgids",
        prune_dead_supervised_pgids
    ),
    code!(
        "hermes_cli.process_identity:own_process_groups",
        own_process_groups
    ),
    code!(
        "hermes_cli.process_identity:release_process_groups",
        release_process_groups
    ),
    code!(
        "hermes_cli.process_identity:release_process_group_once_empty",
        release_process_group_once_empty
    ),
    code!(
        "hermes_cli.process_identity:stop_owned_group_survivors",
        stop_owned_group_survivors
    ),
    code!("hermes_cli.process_identity:spawn_owned", spawn_owned),
    code!(
        "hermes_cli.process_identity:_update_supervised_pgids",
        update_supervised_pgids
    ),
];
