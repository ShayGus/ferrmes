//! `hermes_startup_watchdog` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_startup_watchdog:_process_hermes_home`
fn process_hermes_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_process_hermes_home = world
            .look_up("hermes_constants:get_process_hermes_home")
            .await?;
        world
            .call(&get_process_hermes_home, "__call__", Args::default())
            .await
    })
}

/// `hermes_startup_watchdog:get_startup_watchdog_dump_path`
fn get_startup_watchdog_dump_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let base = if !home.is_none() {
            home.clone()
        } else {
            call(
                world,
                "hermes_startup_watchdog:_process_hermes_home",
                Args::default(),
            )
            .await?
        };
        world
            .call(
                &base,
                "joinpath",
                Args::default()
                    .all(
                        &world
                            .look_up("hermes_startup_watchdog:_DUMP_RELATIVE")
                            .await?,
                        world,
                    )
                    .await?,
            )
            .await
    })
}

/// `hermes_startup_watchdog:startup_watchdog_disabled`
fn startup_watchdog_disabled(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            contains(
                world,
                &world.look_up("hermes_startup_watchdog:_FALSEY").await?,
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "os:environ.get",
                                    Args::new([
                                        world
                                            .look_up("hermes_startup_watchdog:ENV_STARTUP_WATCHDOG")
                                            .await?,
                                        text(""),
                                    ]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_startup_watchdog:resolve_startup_watchdog_timeout`
fn resolve_startup_watchdog_timeout(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([
                        world
                            .look_up("hermes_startup_watchdog:ENV_STARTUP_WATCHDOG_TIMEOUT_S")
                            .await?,
                        text(""),
                    ]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&raw).await? {
            return world
                .look_up("hermes_startup_watchdog:DEFAULT_STARTUP_WATCHDOG_TIMEOUT_S")
                .await;
        }
        let mut value = Val::None;
        let mut done_1 = block(async {
            value = call(world, "builtins:float", Args::new([raw.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
world.call(&world.look_up("hermes_startup_watchdog:logger").await?, "warning", Args::new([text("Ignoring non-numeric %s=%r; using default %.0fs"), world.look_up("hermes_startup_watchdog:ENV_STARTUP_WATCHDOG_TIMEOUT_S").await?, raw.clone(), world.look_up("hermes_startup_watchdog:DEFAULT_STARTUP_WATCHDOG_TIMEOUT_S").await?])).await?;
return Ok(Flow::Return(world.look_up("hermes_startup_watchdog:DEFAULT_STARTUP_WATCHDOG_TIMEOUT_S").await?));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return world
                .look_up("hermes_startup_watchdog:DEFAULT_STARTUP_WATCHDOG_TIMEOUT_S")
                .await;
        }
        call(
            world,
            "builtins:max",
            Args::new([
                value.clone(),
                world
                    .look_up("hermes_startup_watchdog:_MIN_TIMEOUT_S")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_startup_watchdog:_append_dump`
fn append_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let write = locals.take("write");
        let failure_msg = locals.take("failure_msg");
        let mut done_1 = block(async {
            let path = call(
                world,
                "hermes_startup_watchdog:get_startup_watchdog_dump_path",
                Args::default(),
            )
            .await?;
            world
                .call(
                    &world.get(&path, "parent").await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([path.clone(), text("a")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let fh = entered_4;
                world
                    .call(&write, "__call__", Args::new([fh.clone()]))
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
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_startup_watchdog:logger").await?,
                            "debug",
                            Args::new([failure_msg.clone()]).with("exc_info", error_5.clone()),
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

/// `hermes_startup_watchdog:_write_dump_record`
fn write_dump_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.shared("record");
        call(
            world,
            "hermes_startup_watchdog:_append_dump",
            Args::new([
                world.closure(
                    "hermes_startup_watchdog:_write_dump_record.<locals>.<lambda>",
                    &[],
                    write_dump_record_lambda,
                    vec![Param {
                        name: "fh",
                        kind: "",
                        default: None,
                    }],
                    &[("record", &record)],
                ),
                text("Failed to write startup watchdog dump record"),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:_write_dump_record.<locals>.<lambda>`
fn write_dump_record_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fh = locals.take("fh");
        let record = locals.shared("record");
        Ok(world
            .call(
                &fh,
                "write",
                Args::new([op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "json:dumps",
                        Args::new([record.get()]).with("default", world.name("builtins:str")?),
                    )
                    .await?,
                    &text("\n"),
                )
                .await?]),
            )
            .await?)
    })
}

/// `hermes_startup_watchdog:_log_quietly`
fn log_quietly(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let level = locals.take("level");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let mut done_1 = block(async {
            world
                .call(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world.look_up("hermes_startup_watchdog:logger").await?,
                            level.clone(),
                        ]),
                    )
                    .await?,
                    "__call__",
                    Args::new([msg.clone()]).all(&args_, world).await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_startup_watchdog:_mark_lifecycle_exit`
fn mark_lifecycle_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exit_code = locals.take("exit_code");
        let mut done_1 = block(async {
            let mark_exited = world
                .look_up("gateway.lifecycle_ledger:mark_exited")
                .await?;
            world
                .call(
                    &mark_exited,
                    "__call__",
                    Args::new([exit_code.clone()])
                        .with("reason", text("startup_liveness_watchdog")),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_startup_watchdog:StartupWatchdogHandle.__init__`
fn startup_watchdog_handle_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let timeout_s = locals.take("timeout_s");
        let exit_code = locals.take("exit_code");
        world.set(&this, "timeout_s", timeout_s.clone()).await?;
        world.set(&this, "exit_code", exit_code.clone()).await?;
        world
            .set(
                &this,
                "armed_at",
                call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_state",
                world.look_up("hermes_startup_watchdog:_ARMED").await?,
            )
            .await?;
        world
            .set(
                &this,
                "_state_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_deadline",
                op(
                    world,
                    Op::Add,
                    &world.get(&this, "armed_at").await?,
                    &timeout_s,
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_disarmed_event",
                call(world, "threading:Event", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_thread", Val::None).await?;
        world.set(&this, "_extensions", Val::Int(0)).await?;
        world.set(&this, "_lease_until", Val::Float(0.0)).await?;
        world.set(&this, "_lease_phase", Val::None).await?;
        world.set(&this, "_lease_count", Val::Int(0)).await?;
        world
            .set(
                &this,
                "_fire_done",
                call(world, "threading:Event", Args::default()).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle.disarm`
fn startup_watchdog_handle_disarm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_state_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if equal(
                world,
                &world.get(&this, "_state").await?,
                &world.look_up("hermes_startup_watchdog:_ARMED").await?,
            )
            .await?
            {
                world
                    .set(
                        &this,
                        "_state",
                        world.look_up("hermes_startup_watchdog:_DISARMED").await?,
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
        world
            .call(
                &world.get(&this, "_disarmed_event").await?,
                "set",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle.kick`
fn startup_watchdog_handle_kick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let extra_s = locals.take("extra_s");
        let mut extra = Val::None;
        let mut done_1 = block(async {
            extra = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    call(world, "builtins:float", Args::new([extra_s.clone()])).await?,
                ]),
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
                    extra = Val::Float(0.0);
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
        let scope_3 = world.get(&this, "_state_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            world
                .set(
                    &this,
                    "_deadline",
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &call(world, "time:monotonic", Args::default()).await?,
                            &world.get(&this, "timeout_s").await?,
                        )
                        .await?,
                        &extra,
                    )
                    .await?,
                )
                .await?;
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

/// `hermes_startup_watchdog:StartupWatchdogHandle.lease`
fn startup_watchdog_handle_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let expected_s = locals.take("expected_s");
        let phase = locals.take("phase");
        let mut expected = Val::None;
        let mut done_1 = block(async {
            expected = call(world, "builtins:float", Args::new([expected_s.clone()])).await?;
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
        if ordered(world, &expected, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::None);
        }
        expected = call(
            world,
            "builtins:min",
            Args::new([
                expected.clone(),
                world
                    .look_up("hermes_startup_watchdog:_MAX_LEASE_S")
                    .await?,
            ]),
        )
        .await?;
        let scope_3 = world.get(&this, "_state_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            world
                .set(
                    &this,
                    "_lease_until",
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            world.get(&this, "_lease_until").await?,
                            op(
                                world,
                                Op::Add,
                                &call(world, "time:monotonic", Args::default()).await?,
                                &expected,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
            if world.is_true(&phase).await? {
                world
                    .set(
                        &this,
                        "_lease_phase",
                        call(world, "builtins:str", Args::new([phase.clone()])).await?,
                    )
                    .await?;
            }
            let own_5 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_5, "_lease_count").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_5, "_lease_count", new).await?;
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

/// `hermes_startup_watchdog:StartupWatchdogHandle.disarmed`
fn startup_watchdog_handle_disarmed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            equal(
                world,
                &world.get(&this, "_state").await?,
                &world.look_up("hermes_startup_watchdog:_DISARMED").await?,
            )
            .await?,
        ))
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle.is_alive`
fn startup_watchdog_handle_is_alive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = Val::Bool(!world.get(&this, "_thread").await?.is_none());
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &world.get(&this, "_thread").await?,
                        "is_alive",
                        Args::default(),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle.join`
fn startup_watchdog_handle_join(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let timeout = locals.take("timeout");
        if !world.get(&this, "_thread").await?.is_none() {
            world
                .call(
                    &world.get(&this, "_thread").await?,
                    "join",
                    Args::default().with("timeout", timeout.clone()),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle._process_cpu_seconds`
fn startup_watchdog_handle_process_cpu_seconds(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "time:process_time", Args::default()).await?,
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

/// `hermes_startup_watchdog:StartupWatchdogHandle._fire`
fn startup_watchdog_handle_fire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            world
                .call(
                    &call(
                        world,
                        "threading:Thread",
                        Args::default()
                            .with("target", world.get(&this, "_exit_escort").await?)
                            .with("daemon", Val::Bool(true))
                            .with("name", text("gateway-startup-watchdog-exit-escort")),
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
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let elapsed = op(
            world,
            Op::Sub,
            &call(world, "time:monotonic", Args::default()).await?,
            &world.get(&this, "armed_at").await?,
        )
        .await?;
        call(world, "hermes_startup_watchdog:_log_quietly", Args::new([text("critical"), text("Gateway startup did not reach a live event loop within %.0fs (elapsed %.0fs, %d extension(s)), holds no progress lease and shows no CPU progress; dumping all thread stacks and exiting with code %d so the service supervisor can restart it (OOF-298)."), world.get(&this, "timeout_s").await?, elapsed.clone(), world.get(&this, "_extensions").await?, world.get(&this, "exit_code").await?])).await?;
        call(
            world,
            "hermes_startup_watchdog:_write_dump_record",
            Args::new([{
                let new_3 = NewDict::default();
                new_3.put(
                    text("ts"),
                    world
                        .call(
                            &world
                                .call(
                                    &world.look_up("hermes_startup_watchdog:datetime").await?,
                                    "now",
                                    Args::new([world
                                        .look_up("hermes_startup_watchdog:UTC")
                                        .await?]),
                                )
                                .await?,
                            "isoformat",
                            Args::default(),
                        )
                        .await?,
                );
                new_3.put(text("tag"), text("startup_watchdog.fired"));
                new_3.put(
                    text("pid"),
                    call(world, "os:getpid", Args::default()).await?,
                );
                new_3.put(text("timeout_s"), world.get(&this, "timeout_s").await?);
                new_3.put(
                    text("elapsed_s"),
                    call(
                        world,
                        "builtins:round",
                        Args::new([elapsed.clone(), Val::Int(3)]),
                    )
                    .await?,
                );
                new_3.put(text("extensions"), world.get(&this, "_extensions").await?);
                new_3.put(text("lease_count"), world.get(&this, "_lease_count").await?);
                new_3.put(
                    text("last_lease_phase"),
                    world.get(&this, "_lease_phase").await?,
                );
                new_3.put(text("exit_code"), world.get(&this, "exit_code").await?);
                new_3.done()
            }]),
        )
        .await?;
        call(
            world,
            "hermes_startup_watchdog:_append_dump",
            Args::new([
                world.closure(
                    "hermes_startup_watchdog:StartupWatchdogHandle._fire.<locals>.<lambda>",
                    &[],
                    startup_watchdog_handle_fire_lambda,
                    vec![Param {
                        name: "fh",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
                text("Startup watchdog file-based faulthandler dump failed"),
            ]),
        )
        .await?;
        let mut done_4 = block(async {
            call(
                world,
                "faulthandler:dump_traceback",
                Args::default().with("all_threads", Val::Bool(true)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_4 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_startup_watchdog:logger").await?,
                            "debug",
                            Args::new([text("Startup watchdog faulthandler dump failed")])
                                .with("exc_info", error_5.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_6 = block(async {
            let ledger_thread = call(
                world,
                "threading:Thread",
                Args::default()
                    .with(
                        "target",
                        world
                            .look_up("hermes_startup_watchdog:_mark_lifecycle_exit")
                            .await?,
                    )
                    .with("args", Val::tuple([world.get(&this, "exit_code").await?]))
                    .with("daemon", Val::Bool(true))
                    .with("name", text("gateway-startup-watchdog-ledger")),
            )
            .await?;
            world.call(&ledger_thread, "start", Args::default()).await?;
            world
                .call(
                    &ledger_thread,
                    "join",
                    Args::default().with(
                        "timeout",
                        world
                            .look_up("hermes_startup_watchdog:_LEDGER_JOIN_TIMEOUT_S")
                            .await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_6 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.get(&this, "_fire_done").await?,
                "set",
                Args::default(),
            )
            .await?;
        world
            .call(
                &this,
                "_exit",
                Args::new([world.get(&this, "exit_code").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle._fire.<locals>.<lambda>`
fn startup_watchdog_handle_fire_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fh = locals.take("fh");
        Ok(call(
            world,
            "faulthandler:dump_traceback",
            Args::default()
                .with("file", fh.clone())
                .with("all_threads", Val::Bool(true)),
        )
        .await?)
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle._exit_escort`
fn startup_watchdog_handle_exit_escort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "_sleep",
                Args::new([world
                    .look_up("hermes_startup_watchdog:_FIRE_EXIT_BOUND_S")
                    .await?]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "_fire_done").await?,
                        "is_set",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &this,
                "_exit",
                Args::new([world.get(&this, "exit_code").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle._sleep`
fn startup_watchdog_handle_sleep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let seconds = locals.take("seconds");
        call(world, "time:sleep", Args::new([seconds.clone()])).await?;
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle._exit`
fn startup_watchdog_handle_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        call(world, "os:_exit", Args::new([code_.clone()])).await?;
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle._extend_if_armed`
fn startup_watchdog_handle_extend_if_armed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let deadline = locals.take("deadline");
        let scope_1 = world.get(&this, "_state_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !equal(
                world,
                &world.get(&this, "_state").await?,
                &world.look_up("hermes_startup_watchdog:_ARMED").await?,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world.set(&this, "_deadline", deadline.clone()).await?;
            return Ok(Flow::Return(Val::Bool(true)));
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

/// `hermes_startup_watchdog:StartupWatchdogHandle._run`
fn startup_watchdog_handle_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut last_cpu = world
            .call(&this, "_process_cpu_seconds", Args::default())
            .await?;
        let mut deadline = Val::None;
        let mut lease_until = Val::None;
        let mut lease_phase = Val::None;
        loop {
            let scope_1 = world.get(&this, "_state_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                if !equal(
                    world,
                    &world.get(&this, "_state").await?,
                    &world.look_up("hermes_startup_watchdog:_ARMED").await?,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::None));
                }
                deadline = world.get(&this, "_deadline").await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            let remaining = op(
                world,
                Op::Sub,
                &deadline,
                &call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
            if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                if world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "_disarmed_event").await?,
                                "wait",
                                Args::default().with(
                                    "timeout",
                                    call(
                                        world,
                                        "builtins:min",
                                        Args::new([
                                            remaining.clone(),
                                            world
                                                .look_up("hermes_startup_watchdog:_POLL_SLICE_S")
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                ),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Val::None);
                }
                continue;
            }
            let now = call(world, "time:monotonic", Args::default()).await?;
            let scope_3 = world.get(&this, "_state_lock").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                lease_until = world.get(&this, "_lease_until").await?;
                lease_phase = world.get(&this, "_lease_phase").await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            if ordered(world, &lease_until, &now, std::cmp::Ordering::is_gt).await? {
                if !(world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "_extend_if_armed",
                                Args::new([call(
                                    world,
                                    "builtins:max",
                                    Args::new([
                                        lease_until.clone(),
                                        op(
                                            world,
                                            Op::Add,
                                            &now,
                                            &call(
                                                world,
                                                "builtins:min",
                                                Args::new([
                                                    world
                                                        .look_up(
                                                            "hermes_startup_watchdog:_POLL_SLICE_S",
                                                        )
                                                        .await?,
                                                    world.get(&this, "timeout_s").await?,
                                                ]),
                                            )
                                            .await?,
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
                    return Ok(Val::None);
                }
                call(world, "hermes_startup_watchdog:_log_quietly", Args::new([text("warning"), text("Gateway startup exceeded %.0fs but phase %r holds a progress lease for another %.0fs — honoring it."), world.get(&this, "timeout_s").await?, { let first_5 = lease_phase.clone();
if world.is_true(&first_5).await? { first_5 } else { text("unknown") } }, op(world, Op::Sub, &lease_until, &now).await?])).await?;
                last_cpu = world
                    .call(&this, "_process_cpu_seconds", Args::default())
                    .await?;
                continue;
            }
            let cpu = world
                .call(&this, "_process_cpu_seconds", Args::default())
                .await?;
            let window_delta = if !cpu.is_none() && !last_cpu.is_none() {
                op(world, Op::Sub, &cpu, &last_cpu).await?
            } else {
                Val::None
            };
            if !window_delta.is_none()
                && (ordered(
                    world,
                    &window_delta,
                    &world
                        .look_up("hermes_startup_watchdog:_CPU_PROGRESS_MIN_S")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
                && (ordered(
                    world,
                    &world.get(&this, "_extensions").await?,
                    &world
                        .look_up("hermes_startup_watchdog:_MAX_CPU_EXTENSIONS")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                last_cpu = cpu.clone();
                let own_6 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_6, "_extensions").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_6, "_extensions", new).await?;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "_extend_if_armed",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &call(world, "time:monotonic", Args::default()).await?,
                                    &world.get(&this, "timeout_s").await?,
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Val::None);
                }
                call(world, "hermes_startup_watchdog:_log_quietly", Args::new([text("warning"), text("Gateway startup exceeded %.0fs but is consuming CPU (%.1fs this window); extending the startup watchdog deadline (CPU-fallback extension %d of %d — phases doing long legitimate work should call report_startup_progress instead)."), world.get(&this, "timeout_s").await?, window_delta.clone(), world.get(&this, "_extensions").await?, world.look_up("hermes_startup_watchdog:_MAX_CPU_EXTENSIONS").await?])).await?;
                continue;
            }
            let scope_7 = world.get(&this, "_state_lock").await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                if !equal(
                    world,
                    &world.get(&this, "_state").await?,
                    &world.look_up("hermes_startup_watchdog:_ARMED").await?,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::None));
                }
                world
                    .set(
                        &this,
                        "_state",
                        world.look_up("hermes_startup_watchdog:_FIRING").await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            world.call(&this, "_fire", Args::default()).await?;
            return Ok(Val::None);
        }
    })
}

/// `hermes_startup_watchdog:StartupWatchdogHandle._start`
fn startup_watchdog_handle_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let thread = call(
            world,
            "threading:Thread",
            Args::default()
                .with("target", world.get(&this, "_run").await?)
                .with("daemon", Val::Bool(true))
                .with("name", text("gateway-startup-watchdog")),
        )
        .await?;
        let mut done_1 = block(async {
            world.call(&thread, "start", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_startup_watchdog:logger").await?,
                            "debug",
                            Args::new([text("Failed to start gateway startup watchdog")])
                                .with("exc_info", error_2.clone()),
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
        world.set(&this, "_thread", thread.clone()).await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_startup_watchdog:arm_startup_watchdog`
fn arm_startup_watchdog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout_s = locals.take("timeout_s");
        let exit_code = locals.take("exit_code");
        let mut done_1 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_startup_watchdog:startup_watchdog_disabled",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            let scope_2 = world
                .look_up("hermes_startup_watchdog:_handle_lock")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                if (!world
                    .look_up("hermes_startup_watchdog:_handle")
                    .await?
                    .is_none())
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("hermes_startup_watchdog:_handle").await?,
                                    "is_alive",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?
                {
                    return Ok(Flow::Return(
                        world.look_up("hermes_startup_watchdog:_handle").await?,
                    ));
                }
                let resolved = if !timeout_s.is_none()
                    && (ordered(
                        world,
                        &call(world, "builtins:float", Args::new([timeout_s.clone()])).await?,
                        &Val::Int(0),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    call(world, "builtins:float", Args::new([timeout_s.clone()])).await?
                } else {
                    call(
                        world,
                        "hermes_startup_watchdog:resolve_startup_watchdog_timeout",
                        Args::default(),
                    )
                    .await?
                };
                let handle = call(
                    world,
                    "hermes_startup_watchdog:StartupWatchdogHandle",
                    Args::new([resolved.clone(), exit_code.clone()]),
                )
                .await?;
                if !(world
                    .is_true(&world.call(&handle, "_start", Args::default()).await?)
                    .await?)
                {
                    return Ok(Flow::Return(Val::None));
                }
                put_global(world, "hermes_startup_watchdog", "_handle", handle.clone()).await?;
                return Ok(Flow::Return(handle.clone()));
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
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_startup_watchdog:logger").await?,
                            "debug",
                            Args::new([text("Failed to arm gateway startup watchdog")])
                                .with("exc_info", error_4.clone()),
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
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:disarm_startup_watchdog`
fn disarm_startup_watchdog(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let scope_2 = world
                .look_up("hermes_startup_watchdog:_handle_lock")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = world.look_up("hermes_startup_watchdog:_handle").await?;
                put_global(world, "hermes_startup_watchdog", "_handle", Val::None).await?;
                if !handle.is_none() {
                    world.call(&handle, "disarm", Args::default()).await?;
                }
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
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_startup_watchdog:logger").await?,
                            "debug",
                            Args::new([text("Failed to disarm gateway startup watchdog")])
                                .with("exc_info", error_4.clone()),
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

/// `hermes_startup_watchdog:_with_armed_handle`
fn with_armed_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let method = locals.take("method");
        let failure_msg = locals.take("failure_msg");
        let args_ = locals.take("args");
        let mut done_1 = block(async {
            let mut handle = Val::None;
            let scope_2 = world
                .look_up("hermes_startup_watchdog:_handle_lock")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                handle = world.look_up("hermes_startup_watchdog:_handle").await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if !handle.is_none() {
                world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([handle.clone(), method.clone()]),
                        )
                        .await?,
                        "__call__",
                        Args::default().all(&args_, world).await?,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_startup_watchdog:logger").await?,
                            "debug",
                            Args::new([failure_msg.clone()]).with("exc_info", error_4.clone()),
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

/// `hermes_startup_watchdog:kick_startup_watchdog`
fn kick_startup_watchdog(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra_s = locals.take("extra_s");
        call(
            world,
            "hermes_startup_watchdog:_with_armed_handle",
            Args::new([
                text("kick"),
                text("Failed to kick gateway startup watchdog"),
                extra_s.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:report_startup_progress`
fn report_startup_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expected_s = locals.take("expected_s");
        let phase = locals.take("phase");
        call(
            world,
            "hermes_startup_watchdog:_with_armed_handle",
            Args::new([
                text("lease"),
                text("Failed to report startup progress"),
                expected_s.clone(),
                phase.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_startup_watchdog:_reset_for_tests`
fn reset_for_tests(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut handle = Val::None;
        let scope_1 = world
            .look_up("hermes_startup_watchdog:_handle_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            handle = world.look_up("hermes_startup_watchdog:_handle").await?;
            put_global(world, "hermes_startup_watchdog", "_handle", Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !handle.is_none() {
            world.call(&handle, "disarm", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_startup_watchdog:_process_hermes_home",
        process_hermes_home
    ),
    code!(
        "hermes_startup_watchdog:get_startup_watchdog_dump_path",
        get_startup_watchdog_dump_path
    ),
    code!(
        "hermes_startup_watchdog:startup_watchdog_disabled",
        startup_watchdog_disabled
    ),
    code!(
        "hermes_startup_watchdog:resolve_startup_watchdog_timeout",
        resolve_startup_watchdog_timeout
    ),
    code!("hermes_startup_watchdog:_append_dump", append_dump),
    code!(
        "hermes_startup_watchdog:_write_dump_record",
        write_dump_record
    ),
    code!("hermes_startup_watchdog:_log_quietly", log_quietly),
    code!(
        "hermes_startup_watchdog:_mark_lifecycle_exit",
        mark_lifecycle_exit
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle.__init__",
        startup_watchdog_handle_init
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle.disarm",
        startup_watchdog_handle_disarm
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle.kick",
        startup_watchdog_handle_kick
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle.lease",
        startup_watchdog_handle_lease
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle.disarmed",
        startup_watchdog_handle_disarmed
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle.is_alive",
        startup_watchdog_handle_is_alive
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle.join",
        startup_watchdog_handle_join
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle._process_cpu_seconds",
        startup_watchdog_handle_process_cpu_seconds
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle._fire",
        startup_watchdog_handle_fire
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle._exit_escort",
        startup_watchdog_handle_exit_escort
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle._sleep",
        startup_watchdog_handle_sleep
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle._exit",
        startup_watchdog_handle_exit
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle._extend_if_armed",
        startup_watchdog_handle_extend_if_armed
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle._run",
        startup_watchdog_handle_run
    ),
    code!(
        "hermes_startup_watchdog:StartupWatchdogHandle._start",
        startup_watchdog_handle_start
    ),
    code!(
        "hermes_startup_watchdog:arm_startup_watchdog",
        arm_startup_watchdog
    ),
    code!(
        "hermes_startup_watchdog:disarm_startup_watchdog",
        disarm_startup_watchdog
    ),
    code!(
        "hermes_startup_watchdog:_with_armed_handle",
        with_armed_handle
    ),
    code!(
        "hermes_startup_watchdog:kick_startup_watchdog",
        kick_startup_watchdog
    ),
    code!(
        "hermes_startup_watchdog:report_startup_progress",
        report_startup_progress
    ),
    code!("hermes_startup_watchdog:_reset_for_tests", reset_for_tests),
];
