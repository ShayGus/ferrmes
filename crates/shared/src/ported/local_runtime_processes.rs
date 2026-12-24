//! `hermes_cli.local_runtime.processes` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.local_runtime.processes:_WindowsJob.__init__`
fn windows_job_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_api",
                world
                    .call(
                        &world.look_up("ctypes").await?,
                        "WinDLL",
                        Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
                    )
                    .await?,
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("CreateJobObjectW"),
                    list(vec![
                        world.look_up("ctypes:c_void_p").await?,
                        world.look_up("ctypes.wintypes:LPCWSTR").await?,
                    ]),
                    world.look_up("ctypes.wintypes:HANDLE").await?,
                ]),
                Val::tuple([
                    text("SetInformationJobObject"),
                    list(vec![
                        world.look_up("ctypes.wintypes:HANDLE").await?,
                        world.look_up("ctypes:c_int").await?,
                        world.look_up("ctypes:c_void_p").await?,
                        world.look_up("ctypes.wintypes:DWORD").await?,
                    ]),
                    world.look_up("ctypes.wintypes:BOOL").await?,
                ]),
                Val::tuple([
                    text("AssignProcessToJobObject"),
                    list(vec![
                        world.look_up("ctypes.wintypes:HANDLE").await?,
                        world.look_up("ctypes.wintypes:HANDLE").await?,
                    ]),
                    world.look_up("ctypes.wintypes:BOOL").await?,
                ]),
                Val::tuple([
                    text("CloseHandle"),
                    list(vec![world.look_up("ctypes.wintypes:HANDLE").await?]),
                    world.look_up("ctypes.wintypes:BOOL").await?,
                ]),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let name = part_3;
            let args_ = part_4;
            let result = part_5;
            let fn_ = call(
                world,
                "builtins:getattr",
                Args::new([world.get(&this, "_api").await?, name.clone()]),
            )
            .await?;
            world.set(&fn_, "argtypes", args_.clone()).await?;
            world.set(&fn_, "restype", result.clone()).await?;
        }
        world
            .set(
                &this,
                "_handle",
                world
                    .call(
                        &world.get(&this, "_api").await?,
                        "CreateJobObjectW",
                        Args::new([Val::None, Val::None]),
                    )
                    .await?,
            )
            .await?;
        if !(world.is_true(&world.get(&this, "_handle").await?).await?) {
            return Err(raised(
                world,
                &world
                    .call(
                        &world.look_up("ctypes").await?,
                        "WinError",
                        Args::new([world
                            .call(
                                &world.look_up("ctypes").await?,
                                "get_last_error",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await);
        }
        let mut done_6 = block(async {
            let limits = call(
                world,
                "hermes_cli.local_runtime.processes:_ExtendedLimits",
                Args::default(),
            )
            .await?;
            let new_7 = Val::Int(8192);
            world
                .set(
                    &world.get(&limits, "BasicLimitInformation").await?,
                    "LimitFlags",
                    new_7,
                )
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "_api").await?,
                            "SetInformationJobObject",
                            Args::new([
                                world.get(&this, "_handle").await?,
                                Val::Int(9),
                                call(world, "ctypes:byref", Args::new([limits.clone()])).await?,
                                call(world, "ctypes:sizeof", Args::new([limits.clone()])).await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &world
                        .call(
                            &world.look_up("ctypes").await?,
                            "WinError",
                            Args::new([world
                                .call(
                                    &world.look_up("ctypes").await?,
                                    "get_last_error",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                )
                .await);
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_6 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:BaseException")?).await? {
                done_6 = block(async {
                    world.call(&this, "close", Args::default()).await?;
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.local_runtime.processes:_WindowsJob.assign`
fn windows_job_assign(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let proc = locals.take("proc");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "_api").await?,
                        "AssignProcessToJobObject",
                        Args::new([
                            world.get(&this, "_handle").await?,
                            call(
                                world,
                                "builtins:int",
                                Args::new([world.get(&proc, "_handle").await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &world.look_up("ctypes").await?,
                        "WinError",
                        Args::new([world
                            .call(
                                &world.look_up("ctypes").await?,
                                "get_last_error",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.local_runtime.processes:_WindowsJob.close`
fn windows_job_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !world.get(&this, "_handle").await?.is_none() {
                if !(world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "_api").await?,
                                "CloseHandle",
                                Args::new([world.get(&this, "_handle").await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &world
                            .call(
                                &world.look_up("ctypes").await?,
                                "WinError",
                                Args::new([world
                                    .call(
                                        &world.look_up("ctypes").await?,
                                        "get_last_error",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?,
                    )
                    .await);
                }
                world.set(&this, "_handle", Val::None).await?;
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

/// `hermes_cli.local_runtime.processes:server_child_env`
fn server_child_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_env = locals.take("base_env");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&base_env, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!({
                    let mut found_6 = false;
                    let mut each_8 = Each::of(
                        world,
                        &world
                            .look_up("hermes_cli.local_runtime.processes:_CREDENTIAL_ENV_MARKERS")
                            .await?,
                    )
                    .await?;
                    'search_7: while let Some(thing_9) = each_8.next(world).await? {
                        let marker = thing_9;
                        if (contains(
                            world,
                            &world.call(&key, "upper", Args::default()).await?,
                            &marker,
                        )
                        .await?)
                        {
                            found_6 = true;
                            break 'search_7;
                        }
                    }
                    found_6
                })) {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.local_runtime.processes:spawn_server`
fn spawn_server(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cmd = locals.take("cmd");
        let owned = locals.take("owned");
        let kwargs = locals.take("kwargs");
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            if !world.is_true(&owned).await? {
                return Ok(Val::tuple([
                    call(
                        world,
                        "subprocess:Popen",
                        Args::new([cmd.clone()]).all_named(&kwargs, world).await?,
                    )
                    .await?,
                    Val::None,
                ]));
            }
            let spawn_owned = world
                .look_up("hermes_cli.process_identity:spawn_owned")
                .await?;
            return Ok(Val::tuple([
                world
                    .call(
                        &spawn_owned,
                        "__call__",
                        Args::new([cmd.clone()])
                            .with("purpose", text("llama-server"))
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?,
                Val::None,
            ]));
        }
        let job = call(
            world,
            "hermes_cli.local_runtime.processes:_WindowsJob",
            Args::default(),
        )
        .await?;
        let mut proc = Val::None;
        let mut done_1 = block(async {
            put_item(
                world,
                &kwargs,
                &text("creationflags"),
                op(
                    world,
                    Op::Or,
                    &world
                        .call(
                            &kwargs,
                            "get",
                            Args::new([text("creationflags"), Val::Int(0)]),
                        )
                        .await?,
                    &Val::Int(4),
                )
                .await?,
            )
            .await?;
            proc = call(
                world,
                "subprocess:Popen",
                Args::new([cmd.clone()]).all_named(&kwargs, world).await?,
            )
            .await?;
            world
                .call(&job, "assign", Args::new([proc.clone()]))
                .await?;
            world
                .call(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.local_runtime.processes:psutil")
                                .await?,
                            "Process",
                            Args::new([world.get(&proc, "pid").await?]),
                        )
                        .await?,
                    "resume",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(Val::tuple([proc.clone(), job.clone()])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    let done_3 = block(async {
                        if !proc.is_none() {
                            world.call(&proc, "kill", Args::default()).await?;
                            world
                                .call(&proc, "wait", Args::default().with("timeout", Val::Int(10)))
                                .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    let end_4 = block(async {
                        let done_5 = block(async {
                            world.call(&job, "close", Args::default()).await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        let end_6 = block(async {
                            if !proc.is_none() {
                                let mut each_7 = Each::of(
                                    world,
                                    &Val::tuple([
                                        world.get(&proc, "stdin").await?,
                                        world.get(&proc, "stdout").await?,
                                        world.get(&proc, "stderr").await?,
                                    ]),
                                )
                                .await?;
                                while let Some(thing_8) = each_7.next(world).await? {
                                    let stream = thing_8;
                                    if !stream.is_none() {
                                        world.call(&stream, "close", Args::default()).await?;
                                    }
                                }
                                world
                                    .call(
                                        &world.get(&proc, "_handle").await?,
                                        "Close",
                                        Args::default(),
                                    )
                                    .await?;
                            }
                            Ok(Flow::Next)
                        })
                        .await?;
                        match end_6 {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        match done_5? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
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

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.local_runtime.processes:_WindowsJob.__init__",
        windows_job_init
    ),
    code!(
        "hermes_cli.local_runtime.processes:_WindowsJob.assign",
        windows_job_assign
    ),
    code!(
        "hermes_cli.local_runtime.processes:_WindowsJob.close",
        windows_job_close
    ),
    code!(
        "hermes_cli.local_runtime.processes:server_child_env",
        server_child_env
    ),
    code!(
        "hermes_cli.local_runtime.processes:spawn_server",
        spawn_server
    ),
];
