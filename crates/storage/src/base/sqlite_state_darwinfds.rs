//! `persistence.sqlite._state.darwinfds` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.darwinfds:_ScanRequest.__init__`
fn scan_request_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let watched = locals.take("watched");
        let judge = locals.take("judge");
        world.set(&this, "watched", watched.clone()).await?;
        world.set(&this, "judge", judge.clone()).await?;
        world.set(&this, "holders", list(vec![])).await?;
        world.set(&this, "error", Val::None).await?;
        world
            .set(
                &this,
                "done",
                call(world, "threading:Event", Args::default()).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:_ScanPass.__init__`
fn scan_pass_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scan = locals.take("scan");
        let requests = locals.take("requests");
        world.set(&this, "scan", scan.clone()).await?;
        world
            .set(
                &this,
                "requests",
                call(world, "builtins:tuple", Args::new([requests.clone()])).await?,
            )
            .await?;
        world
            .set(
                &this,
                "full",
                call(world, "builtins:frozenset", Args::new([requests.clone()])).await?,
            )
            .await?;
        world.set(&this, "started", Val::Float(0.0)).await?;
        world.set(&this, "expired", Val::Bool(false)).await?;
        world.set(&this, "skip_logged", Val::Bool(false)).await?;
        world
            .set(
                &this,
                "done",
                call(world, "threading:Event", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "thread",
                call(
                    world,
                    "threading:Thread",
                    Args::default()
                        .with("target", world.get(&this, "_run").await?)
                        .with("daemon", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:_ScanPass._run`
fn scan_pass_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut error = Val::None;
        let mut done_1 = block(async {
            let mut request = Val::None;
            let mut literal = Val::None;
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite._state.darwinfds:iter_darwin_fd_targets",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5, part_6, part_7] = unpack(world, &thing_3).await?;
                let pid = part_4;
                let _fd = part_5;
                let target = part_6;
                let identity = part_7;
                let key = world.call(&target, "casefold", Args::default()).await?;
                let mut each_8 = Each::of(world, &world.get(&this, "requests").await?).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    request = thing_9;
                    literal = world
                        .call(
                            &world.get(&request, "watched").await?,
                            "get",
                            Args::new([key.clone()]),
                        )
                        .await?;
                    if !literal.is_none()
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &request,
                                        "judge",
                                        Args::new([identity.clone(), literal.clone()]),
                                    )
                                    .await?,
                            )
                            .await?
                    {
                        world
                            .call(
                                &world.get(&request, "holders").await?,
                                "append",
                                Args::new([Val::tuple([pid.clone(), target.clone()])]),
                            )
                            .await?;
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_10.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.darwinfds:logger")
                                .await?,
                            "debug",
                            Args::new([text("deleted-WAL holder walk failed")])
                                .with("exc_info", error_10.clone()),
                        )
                        .await?;
                    error = exc.clone();
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(world, &error_10, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_10.clone());
                done_1 = block(async {
                    error = exc.clone();
                    return Err(error_10.clone());
                })
                .await;
            }
        }
        block(async {
            world
                .call(
                    &world.get(&this, "scan").await?,
                    "_pass_ended",
                    Args::new([this.clone(), error.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:_DarwinHolderScan.__init__`
fn darwin_holder_scan_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "_reset", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:_DarwinHolderScan._reset`
fn darwin_holder_scan_reset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world.set(&this, "current", Val::None).await?;
        world.set(&this, "queued", list(vec![])).await?;
        world.set(&this, "next_retry", Val::Float(0.0)).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:_DarwinHolderScan.holders`
fn darwin_holder_scan_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let db_path = locals.take("db_path");
        let watched = locals.take("watched");
        let judge = locals.take("judge");
        call(
            world,
            "persistence.sqlite._state.darwinfds:_register_fork_reset",
            Args::default(),
        )
        .await?;
        let request = call(
            world,
            "persistence.sqlite._state.darwinfds:_ScanRequest",
            Args::new([watched.clone(), judge.clone()]),
        )
        .await?;
        let arrived = call(world, "time:monotonic", Args::default()).await?;
        let deadline = op(
            world,
            Op::Add,
            &arrived,
            &world
                .look_up("persistence.sqlite._state.darwinfds:_DARWIN_FD_SCAN_TIMEOUT_SECONDS")
                .await?,
        )
        .await?;
        let [part_1, part_2] = unpack(world, &Val::tuple([Val::None, Val::Bool(true)])).await?;
        let mut skip = part_1;
        let mut loud = part_2;
        let scope_3 = world.get(&this, "lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let running = if (!world.get(&this, "current").await?.is_none())
                && !(world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "current.done").await?,
                                "is_set",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
            {
                world.get(&this, "current").await?
            } else {
                Val::None
            };
            if !running.is_none()
                && world
                    .is_true(&world.get(&running, "expired").await?)
                    .await?
            {
                skip = text("an earlier scan is still running past its budget");
            } else if ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &world.get(&this, "next_retry").await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                skip = text("a scan timed out moments ago");
            } else if !running.is_none() {
                world
                    .set(
                        &running,
                        "requests",
                        op(
                            world,
                            Op::Add,
                            &world.get(&running, "requests").await?,
                            &Val::tuple([request.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "queued").await?,
                        "append",
                        Args::new([request.clone()]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &this,
                        "_start",
                        Args::new([list(vec![request.clone()]), arrived.clone()]),
                    )
                    .await?;
            }
            if !skip.is_none() && (!world.get(&this, "current").await?.is_none()) {
                loud = Val::Bool(
                    !(world
                        .is_true(&world.get(&this, "current.skip_logged").await?)
                        .await?),
                );
                let new_5 = Val::Bool(true);
                world
                    .set(&world.get(&this, "current").await?, "skip_logged", new_5)
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        if !skip.is_none() {
            let log = if world.is_true(&loud).await? {
                world
                    .get(
                        &world
                            .look_up("persistence.sqlite._state.darwinfds:logger")
                            .await?,
                        "warning",
                    )
                    .await?
            } else {
                world
                    .get(
                        &world
                            .look_up("persistence.sqlite._state.darwinfds:logger")
                            .await?,
                        "debug",
                    )
                    .await?
            };
            world
                .call(
                    &log,
                    "__call__",
                    Args::new([
                        text("deleted-WAL holder scan skipped for %s: %s; continuing fail-open"),
                        db_path.clone(),
                        skip.clone(),
                    ]),
                )
                .await?;
            return Ok(list(vec![]));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&request, "done").await?,
                        "wait",
                        Args::new([call(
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
                        .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            let finished = world
                .call(&this, "_give_up", Args::new([request.clone()]))
                .await?;
            if !world.is_true(&finished).await? {
                let found = call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&request, "holders").await?]),
                )
                .await?;
                if world.is_true(&found).await? {
                    return Ok(found.clone());
                }
                world.call(&world.look_up("persistence.sqlite._state.darwinfds:logger").await?, "warning", Args::new([text("deleted-WAL holder scan timed out after %.1fs for %s; continuing fail-open"), world.look_up("persistence.sqlite._state.darwinfds:_DARWIN_FD_SCAN_TIMEOUT_SECONDS").await?, db_path.clone()])).await?;
                return Ok(list(vec![]));
            }
        }
        if (!world.get(&request, "error").await?.is_none())
            && !(world
                .is_true(&world.get(&request, "holders").await?)
                .await?)
        {
            return Err(raised(world, &world.get(&request, "error").await?).await);
        }
        world.get(&request, "holders").await
    })
}

/// `persistence.sqlite._state.darwinfds:_DarwinHolderScan._give_up`
fn darwin_holder_scan_give_up(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let request = locals.take("request");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if world.is_true(&world.call(&world.get(&request, "done").await?, "is_set", Args::default()).await?).await? {
return Ok(Flow::Return(Val::Bool(true)));
}
if contains(world, &world.get(&this, "queued").await?, &request).await? {
world.call(&world.get(&this, "queued").await?, "remove", Args::new([request.clone()])).await?;
}
let walk = world.get(&this, "current").await?;
if !walk.is_none() && !(world.is_true(&world.call(&world.get(&walk, "done").await?, "is_set", Args::default()).await?).await?) && (ordered(world, &op(world, Op::Sub, &call(world, "time:monotonic", Args::default()).await?, &world.get(&walk, "started").await?).await?, &world.look_up("persistence.sqlite._state.darwinfds:_DARWIN_FD_SCAN_TIMEOUT_SECONDS").await?, std::cmp::Ordering::is_ge).await?) {
world.set(&walk, "expired", Val::Bool(true)).await?;
world.set(&this, "next_retry", op(world, Op::Add, &call(world, "time:monotonic", Args::default()).await?, &world.look_up("persistence.sqlite._state.darwinfds:_DARWIN_FD_SCAN_RETRY_DELAY_SECONDS").await?).await?).await?;
}
return Ok(Flow::Return(Val::Bool(false)));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:_DarwinHolderScan._start`
fn darwin_holder_scan_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let requests = locals.take("requests");
        let started = locals.take("started");
        let scan_pass = call(
            world,
            "persistence.sqlite._state.darwinfds:_ScanPass",
            Args::new([this.clone(), requests.clone()]),
        )
        .await?;
        world
            .set(
                &scan_pass,
                "started",
                if started.is_none() {
                    call(world, "time:monotonic", Args::default()).await?
                } else {
                    started.clone()
                },
            )
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&scan_pass, "thread").await?,
                    "start",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite._state.darwinfds:logger")
                                .await?,
                            "debug",
                            Args::new([text("deleted-WAL holder walk did not start")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    let mut each_3 = Each::of(world, &requests).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let request = thing_4;
                        world.set(&request, "error", exc.clone()).await?;
                        world
                            .call(&world.get(&request, "done").await?, "set", Args::default())
                            .await?;
                    }
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.set(&this, "current", scan_pass.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:_DarwinHolderScan._pass_ended`
fn darwin_holder_scan_pass_ended(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scan_pass = locals.take("scan_pass");
        let error = locals.take("error");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut each_3 = Each::of(world, &world.get(&scan_pass, "requests").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let request = thing_4;
                if contains(world, &world.get(&scan_pass, "full").await?, &request).await? {
                    world.set(&request, "error", error.clone()).await?;
                    world
                        .call(&world.get(&request, "done").await?, "set", Args::default())
                        .await?;
                } else if world
                    .is_true(&world.get(&request, "holders").await?)
                    .await?
                    && (contains(world, &world.get(&this, "queued").await?, &request).await?)
                {
                    world
                        .call(
                            &world.get(&this, "queued").await?,
                            "remove",
                            Args::new([request.clone()]),
                        )
                        .await?;
                    world
                        .call(&world.get(&request, "done").await?, "set", Args::default())
                        .await?;
                }
            }
            world
                .call(
                    &world.get(&scan_pass, "done").await?,
                    "set",
                    Args::default(),
                )
                .await?;
            if (is_same(&world.get(&this, "current").await?, &scan_pass))
                && world.is_true(&world.get(&this, "queued").await?).await?
            {
                let [part_5, part_6] = unpack(
                    world,
                    &Val::tuple([world.get(&this, "queued").await?, list(vec![])]),
                )
                .await?;
                let batch = part_5;
                world.set(&this, "queued", part_6).await?;
                world
                    .call(&this, "_start", Args::new([batch.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:_register_fork_reset`
fn register_fork_reset(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &world
                    .look_up("persistence.sqlite._state.darwinfds:_FORK_RESET_REGISTERED")
                    .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.look_up("os").await?, text("register_at_fork")]),
                    )
                    .await?,
                )
                .await?
        {
            put_global(
                world,
                "persistence.sqlite._state.darwinfds",
                "_FORK_RESET_REGISTERED",
                Val::Bool(true),
            )
            .await?;
            call(world, "os:register_at_fork", Args::default().with("after_in_child", world.closure("persistence.sqlite._state.darwinfds:_register_fork_reset.<locals>.<lambda>", &[], register_fork_reset_lambda, vec![], &[]))).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:_register_fork_reset.<locals>.<lambda>`
fn register_fork_reset_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(world
            .call(
                &world
                    .look_up("persistence.sqlite._state.darwinfds:_SCAN")
                    .await?,
                "_reset",
                Args::default(),
            )
            .await?)
    })
}

/// `persistence.sqlite._state.darwinfds:_darwin_libproc`
fn darwin_libproc(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut lib = world
            .look_up("persistence.sqlite._state.darwinfds:_DARWIN_LIBPROC")
            .await?;
        if !lib.is_none() {
            return Ok(lib.clone());
        }
        let ctypes = world.look_up("ctypes").await?;
        lib = world
            .call(
                &ctypes,
                "CDLL",
                Args::new([Val::None]).with("use_errno", Val::Bool(true)),
            )
            .await?;
        let new_1 = world.get(&ctypes, "c_int").await?;
        world
            .set(&world.get(&lib, "proc_listpids").await?, "restype", new_1)
            .await?;
        let new_2 = Val::tuple([
            world.get(&ctypes, "c_uint32").await?,
            world.get(&ctypes, "c_uint32").await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&ctypes, "c_uint32").await?,
        ]);
        world
            .set(&world.get(&lib, "proc_listpids").await?, "argtypes", new_2)
            .await?;
        let new_3 = world.get(&ctypes, "c_int").await?;
        world
            .set(&world.get(&lib, "proc_pidinfo").await?, "restype", new_3)
            .await?;
        let new_4 = Val::tuple([
            world.get(&ctypes, "c_int").await?,
            world.get(&ctypes, "c_int").await?,
            world.get(&ctypes, "c_uint64").await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&ctypes, "c_int").await?,
        ]);
        world
            .set(&world.get(&lib, "proc_pidinfo").await?, "argtypes", new_4)
            .await?;
        let new_5 = world.get(&ctypes, "c_int").await?;
        world
            .set(&world.get(&lib, "proc_pidfdinfo").await?, "restype", new_5)
            .await?;
        let new_6 = Val::tuple([
            world.get(&ctypes, "c_int").await?,
            world.get(&ctypes, "c_int").await?,
            world.get(&ctypes, "c_int").await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&ctypes, "c_int").await?,
        ]);
        world
            .set(&world.get(&lib, "proc_pidfdinfo").await?, "argtypes", new_6)
            .await?;
        put_global(
            world,
            "persistence.sqlite._state.darwinfds",
            "_DARWIN_LIBPROC",
            lib.clone(),
        )
        .await?;
        Ok(lib.clone())
    })
}

/// `persistence.sqlite._state.darwinfds:_darwin_all_pids`
fn darwin_all_pids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lib = locals.take("lib");
        let ctypes = world.look_up("ctypes").await?;
        let mut size = op(world, Op::Mul, &Val::Int(4096), &Val::Int(8)).await?;
        loop {
            let buffer = world
                .call(&ctypes, "create_string_buffer", Args::new([size.clone()]))
                .await?;
            let used = world
                .call(
                    &lib,
                    "proc_listpids",
                    Args::new([
                        world
                            .look_up("persistence.sqlite._state.darwinfds:_DARWIN_ALL_PIDS")
                            .await?,
                        Val::Int(0),
                        buffer.clone(),
                        size.clone(),
                    ]),
                )
                .await?;
            if ordered(world, &used, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                return Ok(list(vec![]));
            }
            if ordered(world, &used, &size, std::cmp::Ordering::is_lt).await? {
                return Ok(list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "struct:unpack_from",
                            Args::new([
                                {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("<");
                                    shown_4 += &shown(
                                        world,
                                        &op(world, Op::Floor, &used, &Val::Int(4)).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_4.push_str("i");
                                    Val::from(shown_4)
                                },
                                world.get(&buffer, "raw").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let pid = thing_3;
                        if !(ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?) {
                            continue;
                        }
                        all_1.push(pid.clone());
                    }
                    all_1
                }));
            }
            size = change(world, Op::Mul, &size, &Val::Int(2)).await?;
        }
    })
}

/// `persistence.sqlite._state.darwinfds:iter_darwin_fd_targets`
fn iter_darwin_fd_targets(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ctypes = world.look_up("ctypes").await?;
        let lib = call(
            world,
            "persistence.sqlite._state.darwinfds:_darwin_libproc",
            Args::default(),
        )
        .await?;
        let mut listing = Val::None;
        let mut used = Val::None;
        let mut offset = Val::None;
        let mut fd = Val::None;
        let mut record = Val::None;
        let mut raw = Val::None;
        let mut identity = Val::None;
        let mut target = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite._state.darwinfds:_darwin_all_pids",
                Args::new([lib.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pid = thing_2;
            let mut size = Val::Int(4096);
            loop {
                listing = world
                    .call(&ctypes, "create_string_buffer", Args::new([size.clone()]))
                    .await?;
                used = world
                    .call(
                        &lib,
                        "proc_pidinfo",
                        Args::new([
                            pid.clone(),
                            world
                                .look_up("persistence.sqlite._state.darwinfds:_DARWIN_PIDLISTFDS")
                                .await?,
                            Val::Int(0),
                            listing.clone(),
                            size.clone(),
                        ]),
                    )
                    .await?;
                if ordered(world, &used, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                    break;
                }
                if ordered(world, &used, &size, std::cmp::Ordering::is_lt).await? {
                    break;
                }
                size = change(world, Op::Mul, &size, &Val::Int(2)).await?;
            }
            let mut each_3 = Each::of(world, &call(world, "builtins:range", Args::new([Val::Int(0), op(world, Op::Add, &op(world, Op::Sub, &used, &world.look_up("persistence.sqlite._state.darwinfds:_DARWIN_PROC_FD_INFO_SIZE").await?).await?, &Val::Int(1)).await?, world.look_up("persistence.sqlite._state.darwinfds:_DARWIN_PROC_FD_INFO_SIZE").await?])).await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                offset = thing_4;
                fd = item(
                    world,
                    &call(
                        world,
                        "struct:unpack_from",
                        Args::new([
                            text("<i"),
                            world.get(&listing, "raw").await?,
                            offset.clone(),
                        ]),
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?;
                record = world
                    .call(
                        &ctypes,
                        "create_string_buffer",
                        Args::new([world
                            .look_up("persistence.sqlite._state.darwinfds:_DARWIN_FD_RECORD_SIZE")
                            .await?]),
                    )
                    .await?;
                if ordered(world, &world.call(&lib, "proc_pidfdinfo", Args::new([pid.clone(), fd.clone(), world.look_up("persistence.sqlite._state.darwinfds:_DARWIN_PIDFDVNODEPATHINFO").await?, record.clone(), world.look_up("persistence.sqlite._state.darwinfds:_DARWIN_FD_RECORD_SIZE").await?])).await?, &Val::Int(0), std::cmp::Ordering::is_le).await? {
continue;
}
                raw = world.get(&record, "raw").await?;
                identity = Val::tuple([
                    item(
                        world,
                        &call(
                            world,
                            "struct:unpack_from",
                            Args::new([
                                text("<I"),
                                raw.clone(),
                                world
                                    .look_up(
                                        "persistence.sqlite._state.darwinfds:_DARWIN_FD_DEV_OFFSET",
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?,
                    item(
                        world,
                        &call(
                            world,
                            "struct:unpack_from",
                            Args::new([
                                text("<Q"),
                                raw.clone(),
                                world
                                    .look_up(
                                        "persistence.sqlite._state.darwinfds:_DARWIN_FD_INO_OFFSET",
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?,
                ]);
                target = world.call(&item(world, &world.call(&item(world, &raw, &slice(world, world.look_up("persistence.sqlite._state.darwinfds:_DARWIN_FD_PATH_OFFSET").await?, Val::None, Val::None).await?).await?, "split", Args::new([Val::from(vec![0]), Val::Int(1)])).await?, &Val::Int(0)).await?, "decode", Args::new([text("utf-8"), text("replace")])).await?;
                locals
                    .give(Val::tuple([
                        pid.clone(),
                        fd.clone(),
                        target.clone(),
                        identity.clone(),
                    ]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.darwinfds:scan_sidecar_holders`
fn scan_sidecar_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let watched = locals.take("watched");
        let judge = locals.take("judge");
        world
            .call(
                &world
                    .look_up("persistence.sqlite._state.darwinfds:_SCAN")
                    .await?,
                "holders",
                Args::new([db_path.clone(), watched.clone(), judge.clone()]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._state.darwinfds:_ScanRequest.__init__",
        scan_request_init
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_ScanPass.__init__",
        scan_pass_init
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_ScanPass._run",
        scan_pass_run
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_DarwinHolderScan.__init__",
        darwin_holder_scan_init
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_DarwinHolderScan._reset",
        darwin_holder_scan_reset
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_DarwinHolderScan.holders",
        darwin_holder_scan_holders
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_DarwinHolderScan._give_up",
        darwin_holder_scan_give_up
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_DarwinHolderScan._start",
        darwin_holder_scan_start
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_DarwinHolderScan._pass_ended",
        darwin_holder_scan_pass_ended
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_register_fork_reset",
        register_fork_reset
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_register_fork_reset.<locals>.<lambda>",
        register_fork_reset_lambda
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_darwin_libproc",
        darwin_libproc
    ),
    code!(
        "persistence.sqlite._state.darwinfds:_darwin_all_pids",
        darwin_all_pids
    ),
    code!(
        "persistence.sqlite._state.darwinfds:iter_darwin_fd_targets",
        iter_darwin_fd_targets
    ),
    code!(
        "persistence.sqlite._state.darwinfds:scan_sidecar_holders",
        scan_sidecar_holders
    ),
];
