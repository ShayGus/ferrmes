//! `agent.deadline` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.deadline:DeadlineExpired.__init__`
fn deadline_expired_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let label = locals.take("label");
        let timeout_s = locals.take("timeout_s");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("agent.deadline:DeadlineExpired"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("deadline expired after ");
                    shown_1 += &shown(world, &timeout_s, ' ', ".1f").await?;
                    shown_1.push_str("s: ");
                    shown_1 += &shown(world, &label, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        world.set(&this, "label", label.clone()).await?;
        world.set(&this, "timeout_s", timeout_s.clone()).await?;
        Ok(Val::None)
    })
}

/// `agent.deadline:SuspectableBackend.mark_suspect`
fn suspectable_backend_mark_suspect(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `agent.deadline:_mark_backend_suspect`
fn mark_backend_suspect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backend = locals.take("backend");
        let label = locals.take("label");
        let timeout_s = locals.take("timeout_s");
        if backend.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let mark = call(
                world,
                "builtins:getattr",
                Args::new([backend.clone(), text("mark_suspect"), Val::None]),
            )
            .await?;
            if world
                .is_true(&call(world, "builtins:callable", Args::new([mark.clone()])).await?)
                .await?
            {
                world
                    .call(
                        &mark,
                        "__call__",
                        Args::new([{
                            let mut shown_2 = String::new();
                            shown_2 += &shown(world, &label, ' ', "").await?;
                            shown_2.push_str(" timed out after ");
                            shown_2 += &shown(world, &timeout_s, ' ', ".1f").await?;
                            shown_2.push_str("s");
                            Val::from(shown_2)
                        }]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.deadline:logger").await?,
                            "debug",
                            Args::new([text("deadline mark_suspect failed")])
                                .with("exc_info", error_3.clone()),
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

/// `agent.deadline:_result`
fn result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let start = locals.take("start");
        let timeout_s = locals.take("timeout_s");
        let label = locals.take("label");
        let value = locals.take("value");
        let timed_out = locals.take("timed_out");
        call(
            world,
            "agent.deadline:BoundedResult",
            Args::default()
                .with("timed_out", timed_out.clone())
                .with("value", value.clone())
                .with(
                    "elapsed_s",
                    op(
                        world,
                        Op::Sub,
                        &call(world, "time:monotonic", Args::default()).await?,
                        &start,
                    )
                    .await?,
                )
                .with("timeout_s", timeout_s.clone())
                .with("label", label.clone()),
        )
        .await
    })
}

/// `agent.deadline:clamp_timeout`
fn clamp_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        if timeout.is_none() {
            return Ok(Val::None);
        }
        let mut value = Val::None;
        let mut done_1 = block(async {
            value = call(world, "builtins:float", Args::new([timeout.clone()])).await?;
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
                    world
                        .call(
                            &world.look_up("agent.deadline:logger").await?,
                            "warning",
                            Args::new([
                                text(
                                    "clamp_timeout: non-numeric timeout %r; treating as unbounded",
                                ),
                                timeout.clone(),
                            ]),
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
        if !equal(world, &value, &value).await? {
            world
                .call(
                    &world.look_up("agent.deadline:logger").await?,
                    "warning",
                    Args::new([text("clamp_timeout: NaN timeout; treating as unbounded")]),
                )
                .await?;
            return Ok(Val::None);
        }
        Ok(
            if ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                Val::None
            } else {
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        value.clone(),
                        world.look_up("agent.deadline:MAX_SAFE_TIMEOUT_S").await?,
                    ]),
                )
                .await?
            },
        )
    })
}

/// `agent.deadline:poll_until`
fn poll_until(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let predicate = locals.take("predicate");
        let timeout = locals.take("timeout");
        let interval = locals.take("interval");
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout,
        )
        .await?;
        loop {
            let result = world.call(&predicate, "__call__", Args::default()).await?;
            if world.is_true(&result).await? {
                return Ok(result.clone());
            }
            let remaining = op(
                world,
                Op::Sub,
                &deadline,
                &call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
            if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                return Ok(result.clone());
            }
            call(
                world,
                "time:sleep",
                Args::new([call(
                    world,
                    "builtins:min",
                    Args::new([interval.clone(), remaining.clone()]),
                )
                .await?]),
            )
            .await?;
        }
    })
}

/// `agent.deadline:_timeouts_section`
fn timeouts_section(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            let section = world
                .call(
                    &world
                        .call(&load_config_readonly, "__call__", Args::default())
                        .await?,
                    "get",
                    Args::new([text("timeouts")]),
                )
                .await?;
            return Ok(Flow::Return(
                if world
                    .is_instance(&section, &world.name("builtins:dict")?)
                    .await?
                {
                    section.clone()
                } else {
                    NewDict::default().done()
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.deadline:logger").await?,
                            "debug",
                            Args::new([text("timeouts: config read failed; using defaults")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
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

/// `agent.deadline:_lookup_dotted`
fn lookup_dotted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let section = locals.take("section");
        let key = locals.take("key");
        let mut node = section.clone();
        let mut each_1 = Each::of(
            world,
            &world.call(&key, "split", Args::new([text(".")])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let part = thing_2;
            if !(world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?)
                || (!contains(world, &node, &part).await?)
            {
                return Ok(Val::None);
            }
            node = item(world, &node, &part).await?;
        }
        Ok(node.clone())
    })
}

/// `agent.deadline:resolve_timeout`
fn resolve_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let default = locals.take("default");
        let env_var = locals.take("env_var");
        let raw = call(
            world,
            "agent.deadline:_lookup_dotted",
            Args::new([
                call(world, "agent.deadline:_timeouts_section", Args::default()).await?,
                key.clone(),
            ]),
        )
        .await?;
        if !raw.is_none() {
            if !(world
                .is_instance(&raw, &world.name("builtins:bool")?)
                .await?)
            {
                let mut done_1 = block(async {
                    let value = call(world, "builtins:float", Args::new([raw.clone()])).await?;
                    if equal(world, &value, &value).await? {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "agent.deadline:clamp_timeout",
                                Args::new([value.clone()]),
                            )
                            .await?,
                        ));
                    }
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
                        done_1 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_1? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
            world
                .call(
                    &world.look_up("agent.deadline:logger").await?,
                    "warning",
                    Args::new([
                        text("timeouts.%s: invalid value %r in config.yaml; ignoring"),
                        key.clone(),
                        raw.clone(),
                    ]),
                )
                .await?;
        }
        if world.is_true(&env_var).await? {
            let env_raw = world
                .call(
                    &call(world, "os:getenv", Args::new([env_var.clone(), text("")])).await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&env_raw).await? {
                let mut done_3 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "agent.deadline:clamp_timeout",
                            Args::new([call(
                                world,
                                "builtins:float",
                                Args::new([env_raw.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    ));
                })
                .await;
                if let Err(error_4) = &done_3 {
                    let error_4 = error_4.clone();
                    if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                        done_3 = block(async {
                            world
                                .call(
                                    &world.look_up("agent.deadline:logger").await?,
                                    "warning",
                                    Args::new([
                                        text("invalid %s=%r; ignoring"),
                                        env_var.clone(),
                                        env_raw.clone(),
                                    ]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_3? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
        }
        call(
            world,
            "agent.deadline:clamp_timeout",
            Args::new([default.clone()]),
        )
        .await
    })
}

/// `agent.deadline:_consume_abandoned`
fn consume_abandoned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let mut done_1 = block(async {
            if !(world
                .is_true(&world.call(&task, "cancelled", Args::default()).await?)
                .await?)
            {
                world.call(&task, "exception", Args::default()).await?;
            }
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

/// `agent.deadline:_abandon`
fn abandon(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        world.call(&task, "cancel", Args::default()).await?;
        world
            .call(
                &task,
                "add_done_callback",
                Args::new([world.look_up("agent.deadline:_consume_abandoned").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.deadline:_run_abandon_cleanup`
fn run_abandon_cleanup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let on_abandon = locals.take("on_abandon");
        let mut done_1 = block(async {
            world
                .wait(world.call(&on_abandon, "__call__", Args::default()).await?)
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
                            &world.look_up("agent.deadline:logger").await?,
                            "debug",
                            Args::new([text("deadline abandon-cleanup failed")])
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

/// `agent.deadline:_dump_blocked_loop_diagnostics`
fn dump_blocked_loop_diagnostics(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let timeout_s = locals.take("timeout_s");
        world.call(&world.look_up("agent.deadline:logger").await?, "warning", Args::new([text("[deadline] %r deadline (%.0fs) expired but the event loop has not processed the expiry after a further %.0fs — the loop thread appears BLOCKED in a synchronous call, which is why no asyncio timeout can fire. Dumping all thread stacks to stderr to identify the blocking frame."), label.clone(), timeout_s.clone(), world.look_up("agent.deadline:_LOOP_BLOCKED_DUMP_GRACE_S").await?])).await?;
        let mut done_1 = block(async {
            call(
                world,
                "faulthandler:dump_traceback",
                Args::default().with("all_threads", Val::Bool(true)),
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
                            &world.look_up("agent.deadline:logger").await?,
                            "debug",
                            Args::new([text("faulthandler traceback dump failed")])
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

/// `agent.deadline:run_bounded_async`
fn run_bounded_async(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let awaitable = locals.take("awaitable");
        let timeout = locals.take("timeout");
        let label = locals.shared("label");
        let on_abandon = locals.take("on_abandon");
        let dump_on_blocked_loop = locals.take("dump_on_blocked_loop");
        let backend = locals.take("backend");
        let timeout_s = Shared::of(
            call(
                world,
                "agent.deadline:clamp_timeout",
                Args::new([timeout.clone()]),
            )
            .await?,
        );
        let start = call(world, "time:monotonic", Args::default()).await?;
        if timeout_s.get().is_none() {
            return call(
                world,
                "agent.deadline:_result",
                Args::new([start.clone(), Val::None, label.get()])
                    .with("value", world.wait(awaitable.clone()).await?),
            )
            .await;
        }
        let task = call(
            world,
            "asyncio:ensure_future",
            Args::new([awaitable.clone()]),
        )
        .await?;
        let loop_ = Shared::of(call(world, "asyncio:get_running_loop", Args::default()).await?);
        let deadline = Shared::of(
            world
                .call(&loop_.get(), "create_future", Args::default())
                .await?,
        );
        let loop_processed_expiry =
            Shared::of(call(world, "threading:Event", Args::default()).await?);
        let mark_expired = Shared::of(world.closure(
            "agent.deadline:run_bounded_async.<locals>._mark_expired",
            &[],
            run_bounded_async_mark_expired,
            vec![],
            &[
                ("deadline", &deadline),
                ("loop_processed_expiry", &loop_processed_expiry),
            ],
        ));
        let watchdog_check = world.closure(
            "agent.deadline:run_bounded_async.<locals>._watchdog_check",
            &[],
            run_bounded_async_watchdog_check,
            vec![],
            &[
                ("label", &label),
                ("loop_processed_expiry", &loop_processed_expiry),
                ("timeout_s", &timeout_s),
            ],
        );
        let timers = list(vec![
            call(
                world,
                "threading:Timer",
                Args::new([
                    timeout_s.get(),
                    world.closure(
                        "agent.deadline:run_bounded_async.<locals>.<lambda>",
                        &[],
                        run_bounded_async_lambda,
                        vec![],
                        &[("_mark_expired", &mark_expired), ("loop", &loop_)],
                    ),
                ]),
            )
            .await?,
        ]);
        if world.is_true(&dump_on_blocked_loop).await? {
            world
                .call(
                    &timers,
                    "append",
                    Args::new([call(
                        world,
                        "threading:Timer",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &timeout_s.get(),
                                &world
                                    .look_up("agent.deadline:_LOOP_BLOCKED_DUMP_GRACE_S")
                                    .await?,
                            )
                            .await?,
                            watchdog_check.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        let mut t = Val::None;
        let mut each_1 = Each::of(world, &timers).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            t = thing_2;
            world.set(&t, "daemon", Val::Bool(true)).await?;
            world.call(&t, "start", Args::default()).await?;
        }
        let done_3 = block(async {
            let mut done = Val::None;
            let mut done_4 = block(async {
                let [part_5, part_6] = unpack(
                    world,
                    &world
                        .wait(
                            call(
                                world,
                                "asyncio:wait",
                                Args::new([set(world, vec![task.clone(), deadline.get()]).await?])
                                    .with(
                                        "return_when",
                                        world.look_up("asyncio:FIRST_COMPLETED").await?,
                                    ),
                            )
                            .await?,
                        )
                        .await?,
                )
                .await?;
                done = part_5;
                let _unused = part_6;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_4 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &world.look_up("asyncio:CancelledError").await?,
                )
                .await?
                {
                    done_4 = block(async {
                        call(world, "agent.deadline:_abandon", Args::new([task.clone()])).await?;
                        return Err(error_7.clone());
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if contains(world, &done, &task).await? {
                if !(world
                    .is_true(&world.call(&deadline.get(), "done", Args::default()).await?)
                    .await?)
                {
                    world
                        .call(&deadline.get(), "cancel", Args::default())
                        .await?;
                }
                return Ok(Flow::Return(
                    call(
                        world,
                        "agent.deadline:_result",
                        Args::new([start.clone(), timeout_s.get(), label.get()])
                            .with("value", world.wait(task.clone()).await?),
                    )
                    .await?,
                ));
            }
            call(world, "agent.deadline:_abandon", Args::new([task.clone()])).await?;
            if !on_abandon.is_none() {
                world
                    .call(
                        &call(
                            world,
                            "asyncio:ensure_future",
                            Args::new([call(
                                world,
                                "agent.deadline:_run_abandon_cleanup",
                                Args::new([on_abandon.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                        "add_done_callback",
                        Args::new([world.look_up("agent.deadline:_consume_abandoned").await?]),
                    )
                    .await?;
            }
            call(
                world,
                "agent.deadline:_mark_backend_suspect",
                Args::new([backend.clone(), label.get(), timeout_s.get()]),
            )
            .await?;
            world
                .call(
                    &world.look_up("agent.deadline:logger").await?,
                    "warning",
                    Args::new([
                        text("[deadline] %r timed out after %.1fs; task abandoned"),
                        label.get(),
                        timeout_s.get(),
                    ]),
                )
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.deadline:_result",
                    Args::new([start.clone(), timeout_s.get(), label.get()])
                        .with("timed_out", Val::Bool(true)),
                )
                .await?,
            ));
        })
        .await;
        let end_8 = block(async {
            let mut each_9 = Each::of(world, &timers).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                t = thing_10;
                world.call(&t, "cancel", Args::default()).await?;
            }
            world
                .call(&loop_processed_expiry.get(), "set", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_8 {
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

/// `agent.deadline:run_bounded_async.<locals>._mark_expired`
fn run_bounded_async_mark_expired(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline = locals.shared("deadline");
        let loop_processed_expiry = locals.shared("loop_processed_expiry");
        world
            .call(&loop_processed_expiry.get(), "set", Args::default())
            .await?;
        if !(world
            .is_true(&world.call(&deadline.get(), "done", Args::default()).await?)
            .await?)
        {
            world
                .call(&deadline.get(), "set_result", Args::new([Val::None]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.deadline:run_bounded_async.<locals>._watchdog_check`
fn run_bounded_async_watchdog_check(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.shared("label");
        let loop_processed_expiry = locals.shared("loop_processed_expiry");
        let timeout_s = locals.shared("timeout_s");
        if !(world
            .is_true(
                &world
                    .call(&loop_processed_expiry.get(), "is_set", Args::default())
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "agent.deadline:_dump_blocked_loop_diagnostics",
                Args::new([label.get(), timeout_s.get()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.deadline:run_bounded_async.<locals>.<lambda>`
fn run_bounded_async_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mark_expired = locals.shared("_mark_expired");
        let loop_ = locals.shared("loop");
        Ok(world
            .call(
                &loop_.get(),
                "call_soon_threadsafe",
                Args::new([mark_expired.get()]),
            )
            .await?)
    })
}

/// `agent.deadline:run_bounded_sync`
fn run_bounded_sync(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.shared("fn");
        let timeout = locals.take("timeout");
        let label = locals.take("label");
        let on_timeout = locals.take("on_timeout");
        let backend = locals.take("backend");
        let timeout_s = call(
            world,
            "agent.deadline:clamp_timeout",
            Args::new([timeout.clone()]),
        )
        .await?;
        let start = call(world, "time:monotonic", Args::default()).await?;
        if timeout_s.is_none() {
            return call(
                world,
                "agent.deadline:_result",
                Args::new([start.clone(), Val::None, label.clone()]).with(
                    "value",
                    world.call(&fn_.get(), "__call__", Args::default()).await?,
                ),
            )
            .await;
        }
        let box_ = Shared::of(NewDict::default().done());
        let done = Shared::of(call(world, "threading:Event", Args::default()).await?);
        let ctx = Shared::of(call(world, "contextvars:copy_context", Args::default()).await?);
        let worker = world.closure(
            "agent.deadline:run_bounded_sync.<locals>._worker",
            &[],
            run_bounded_sync_worker,
            vec![],
            &[("box", &box_), ("ctx", &ctx), ("done", &done), ("fn", &fn_)],
        );
        world
            .call(
                &call(
                    world,
                    "threading:Thread",
                    Args::default()
                        .with("target", worker.clone())
                        .with("name", {
                            let mut shown_1 = String::new();
                            shown_1.push_str("deadline-");
                            shown_1 += &shown(world, &label, ' ', "").await?;
                            Val::from(shown_1)
                        })
                        .with("daemon", Val::Bool(true)),
                )
                .await?,
                "start",
                Args::default(),
            )
            .await?;
        let deadline = op(world, Op::Add, &start, &timeout_s).await?;
        while !(world
            .is_true(&world.call(&done.get(), "is_set", Args::default()).await?)
            .await?)
        {
            let remaining = op(
                world,
                Op::Sub,
                &deadline,
                &call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
            if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                break;
            }
            world
                .call(
                    &done.get(),
                    "wait",
                    Args::new([call(
                        world,
                        "builtins:min",
                        Args::new([
                            world
                                .look_up("agent.deadline:_BOUNDED_SYNC_WAIT_SLICE_S")
                                .await?,
                            remaining.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        if !(world
            .is_true(&world.call(&done.get(), "is_set", Args::default()).await?)
            .await?)
        {
            world
                .call(
                    &world.look_up("agent.deadline:logger").await?,
                    "warning",
                    Args::new([
                        text("[deadline] %r timed out after %.1fs; worker abandoned"),
                        label.clone(),
                        timeout_s.clone(),
                    ]),
                )
                .await?;
            call(
                world,
                "agent.deadline:_mark_backend_suspect",
                Args::new([backend.clone(), label.clone(), timeout_s.clone()]),
            )
            .await?;
            if !on_timeout.is_none() {
                let mut done_2 = block(async {
                    world.call(&on_timeout, "__call__", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_3) = &done_2 {
                    let error_3 = error_3.clone();
                    if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                        done_2 = block(async {
                            world
                                .call(
                                    &world.look_up("agent.deadline:logger").await?,
                                    "debug",
                                    Args::new([text("deadline on_timeout callback failed")])
                                        .with("exc_info", error_3.clone()),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_2? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
            return call(
                world,
                "agent.deadline:_result",
                Args::new([start.clone(), timeout_s.clone(), label.clone()])
                    .with("timed_out", Val::Bool(true)),
            )
            .await;
        }
        if contains(world, &box_.get(), &text("exc")).await? {
            return Err(raised(world, &item(world, &box_.get(), &text("exc")).await?).await);
        }
        call(
            world,
            "agent.deadline:_result",
            Args::new([start.clone(), timeout_s.clone(), label.clone()]).with(
                "value",
                world
                    .call(&box_.get(), "get", Args::new([text("value")]))
                    .await?,
            ),
        )
        .await
    })
}

/// `agent.deadline:run_bounded_sync.<locals>._worker`
fn run_bounded_sync_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let box_ = locals.shared("box");
        let ctx = locals.shared("ctx");
        let done = locals.shared("done");
        let fn_ = locals.shared("fn");
        let mut done_1 = block(async {
            let new_2 = world
                .call(&ctx.get(), "run", Args::new([fn_.get()]))
                .await?;
            put_item(world, &box_.get(), &text("value"), new_2).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    let new_4 = exc.clone();
                    put_item(world, &box_.get(), &text("exc"), new_4).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_5 = block(async {
            world.call(&done.get(), "set", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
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

/// `agent.deadline:_process_tree_snapshot`
fn process_tree_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let hard_kill = locals.take("hard_kill");
        let mut descendants = list(vec![]);
        let stopped = list(vec![]);
        let mut process = Val::None;
        let done_1 = block(async {
            let mut done_2 = block(async {
                let psutil = world.look_up("psutil").await?;
                let root = world
                    .call(&psutil, "Process", Args::new([pid.clone()]))
                    .await?;
                descendants = world
                    .call(
                        &root,
                        "children",
                        Args::default().with("recursive", Val::Bool(true)),
                    )
                    .await?;
                if world.is_true(&hard_kill).await? {
                    let mut pending = list(vec![root.clone()]);
                    let seen = set(
                        world,
                        vec![call(world, "os:getpid", Args::default()).await?],
                    )
                    .await?;
                    let known = {
                        let new_3 = NewDict::default();
                        let mut each_4 = Each::of(world, &descendants).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let process_2 = thing_5;
                            new_3.put(world.get(&process_2, "pid").await?, process_2.clone());
                        }
                        new_3.done()
                    };
                    let stop_deadline = op(
                        world,
                        Op::Add,
                        &call(world, "time:monotonic", Args::default()).await?,
                        &Val::Float(1.0),
                    )
                    .await?;
                    let mut status = Val::None;
                    while world.is_true(&pending).await? {
                        let mut each_6 = Each::of(world, &pending).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            process = thing_7;
                            if contains(world, &seen, &world.get(&process, "pid").await?).await? {
                                continue;
                            }
                            world
                                .call(&seen, "add", Args::new([world.get(&process, "pid").await?]))
                                .await?;
                            if ordered(
                                world,
                                &call(world, "time:monotonic", Args::default()).await?,
                                &stop_deadline,
                                std::cmp::Ordering::is_ge,
                            )
                            .await?
                            {
                                return Err(raised(
                                    world,
                                    &call(
                                        world,
                                        "builtins:TimeoutError",
                                        Args::new([text(
                                            "process tree did not stop before snapshot deadline",
                                        )]),
                                    )
                                    .await?,
                                )
                                .await);
                            }
                            let mut done_8 = block(async {
                                status = world.call(&process, "status", Args::default()).await?;
                                if contains(
                                    world,
                                    &Val::tuple([
                                        world.get(&psutil, "STATUS_ZOMBIE").await?,
                                        world.get(&psutil, "STATUS_DEAD").await?,
                                    ]),
                                    &status,
                                )
                                .await?
                                {
                                    return Ok(Flow::Continue);
                                }
                                if !equal(
                                    world,
                                    &status,
                                    &world.get(&psutil, "STATUS_STOPPED").await?,
                                )
                                .await?
                                {
                                    world.call(&process, "suspend", Args::default()).await?;
                                    world
                                        .call(&stopped, "append", Args::new([process.clone()]))
                                        .await?;
                                }
                                while !equal(
                                    world,
                                    &world.call(&process, "status", Args::default()).await?,
                                    &world.get(&psutil, "STATUS_STOPPED").await?,
                                )
                                .await?
                                {
                                    if ordered(
                                        world,
                                        &call(world, "time:monotonic", Args::default()).await?,
                                        &stop_deadline,
                                        std::cmp::Ordering::is_ge,
                                    )
                                    .await?
                                    {
                                        return Err(raised(
                                            world,
                                            &call(
                                                world,
                                                "builtins:TimeoutError",
                                                Args::new([text(
                                                    "process did not stop before snapshot deadline",
                                                )]),
                                            )
                                            .await?,
                                        )
                                        .await);
                                    }
                                    call(world, "time:sleep", Args::new([Val::Float(0.001)]))
                                        .await?;
                                }
                                Ok(Flow::Next)
                            })
                            .await;
                            if let Err(error_9) = &done_8 {
                                let error_9 = error_9.clone();
                                if takes(
                                    world,
                                    &error_9,
                                    &world.get(&psutil, "NoSuchProcess").await?,
                                )
                                .await?
                                {
                                    done_8 = block(async {
                                        return Ok(Flow::Continue);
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
                        }
                        let mut each_10 = Each::of(
                            world,
                            &world
                                .call(
                                    &root,
                                    "children",
                                    Args::default().with("recursive", Val::Bool(true)),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            process = thing_11;
                            world
                                .call(
                                    &known,
                                    "setdefault",
                                    Args::new([world.get(&process, "pid").await?, process.clone()]),
                                )
                                .await?;
                        }
                        descendants = call(
                            world,
                            "builtins:list",
                            Args::new([world.call(&known, "values", Args::default()).await?]),
                        )
                        .await?;
                        pending = list({
                            let mut all_12 = Vec::new();
                            let mut each_13 = Each::of(world, &descendants).await?;
                            while let Some(thing_14) = each_13.next(world).await? {
                                let process_2 = thing_14;
                                if !(!contains(world, &seen, &world.get(&process_2, "pid").await?)
                                    .await?)
                                {
                                    continue;
                                }
                                all_12.push(process_2.clone());
                            }
                            all_12
                        });
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_2 {
                let error_15 = error_15.clone();
                if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async {
                        world
                            .call(
                                &world.look_up("agent.deadline:logger").await?,
                                "debug",
                                Args::new([
                                    text("kill_process_tree: snapshot incomplete for pid %s"),
                                    pid.clone(),
                                ])
                                .with("exc_info", error_15.clone()),
                            )
                            .await?;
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
            locals.give(descendants.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_16 = block(async {
            let mut each_17 = Each::of(world, &stopped).await?;
            while let Some(thing_18) = each_17.next(world).await? {
                process = thing_18;
                let mut done_19 = block(async {
                    world.call(&process, "resume", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_20) = &done_19 {
                    let error_20 = error_20.clone();
                    if takes(world, &error_20, &world.name("builtins:Exception")?).await? {
                        done_19 = block(async {
                            world
                                .call(
                                    &world.look_up("agent.deadline:logger").await?,
                                    "debug",
                                    Args::new([text(
                                        "kill_process_tree: target already gone or resume refused",
                                    )])
                                    .with("exc_info", error_20.clone()),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_19? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_16 {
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

/// `agent.deadline:kill_process_tree`
fn kill_process_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut sig = locals.take("sig");
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            let mut creationflags = Val::None;
            let mut done_1 = block(async {
                let windows_hide_flags = world
                    .look_up("hermes_cli._subprocess_compat:windows_hide_flags")
                    .await?;
                creationflags = world
                    .call(&windows_hide_flags, "__call__", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        creationflags = Val::Int(0);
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
                let proc = call(
                    world,
                    "subprocess:run",
                    Args::new([list(vec![
                        text("taskkill"),
                        text("/F"),
                        text("/T"),
                        text("/PID"),
                        call(world, "builtins:str", Args::new([pid.clone()])).await?,
                    ])])
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("capture_output", Val::Bool(true))
                    .with("timeout", Val::Int(15))
                    .with("check", Val::Bool(false))
                    .with("creationflags", creationflags.clone()),
                )
                .await?;
                return Ok(Flow::Return(Val::Bool(
                    equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await?,
                )));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("agent.deadline:logger").await?,
                                "debug",
                                Args::new([
                                    text("kill_process_tree: taskkill failed for pid %s"),
                                    pid.clone(),
                                ])
                                .with("exc_info", error_4.clone()),
                            )
                            .await?;
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let signal = world.look_up("signal").await?;
        if sig.is_none() {
            sig = world.get(&signal, "SIGKILL").await?;
        }
        let scope_5 = call(
            world,
            "agent.deadline:_process_tree_snapshot",
            Args::new([call(world, "builtins:int", Args::new([pid.clone()])).await?]).with(
                "hard_kill",
                Val::Bool(equal(world, &sig, &world.get(&signal, "SIGKILL").await?).await?),
            ),
        )
        .await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
            let descendants = entered_7;
            let mut signalled = Val::Bool(false);
            let mut each_8 = Each::of(
                world,
                &call(world, "builtins:reversed", Args::new([descendants.clone()])).await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let child = thing_9;
                let mut done_10 = block(async {
                    if world
                        .is_true(&world.call(&child, "is_running", Args::default()).await?)
                        .await?
                    {
                        world
                            .call(&child, "send_signal", Args::new([sig.clone()]))
                            .await?;
                        signalled = Val::Bool(true);
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_11) = &done_10 {
                    let error_11 = error_11.clone();
                    if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                        done_10 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_10? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            let mut pgid = Val::None;
            let mut done_12 = block(async {
                pgid = call(world, "os:getpgid", Args::new([pid.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_12 {
                let error_13 = error_13.clone();
                if takes(
                    world,
                    &error_13,
                    &Val::tuple([
                        world.name("builtins:ProcessLookupError")?,
                        world.name("builtins:PermissionError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_12 = block(async {
                        pgid = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_12? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let mut done_14 = block(async {
                if !pgid.is_none() && (equal(world, &pgid, &pid).await?) {
                    call(world, "os:killpg", Args::new([pgid.clone(), sig.clone()])).await?;
                } else {
                    call(world, "os:kill", Args::new([pid.clone(), sig.clone()])).await?;
                }
                signalled = Val::Bool(true);
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_14 {
                let error_15 = error_15.clone();
                if takes(
                    world,
                    &error_15,
                    &world.name("builtins:ProcessLookupError")?,
                )
                .await?
                {
                    done_14 = block(async { Ok(Flow::Next) }).await;
                } else if takes(
                    world,
                    &error_15,
                    &Val::tuple([
                        world.name("builtins:PermissionError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_14 = block(async {
                        world
                            .call(
                                &world.look_up("agent.deadline:logger").await?,
                                "debug",
                                Args::new([
                                    text("kill_process_tree: signal failed for pid %s"),
                                    pid.clone(),
                                ])
                                .with("exc_info", error_15.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_14? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(signalled.clone()));
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.deadline:DeadlineExpired.__init__",
        deadline_expired_init
    ),
    code!(
        "agent.deadline:SuspectableBackend.mark_suspect",
        suspectable_backend_mark_suspect
    ),
    code!("agent.deadline:_mark_backend_suspect", mark_backend_suspect),
    code!("agent.deadline:_result", result),
    code!("agent.deadline:clamp_timeout", clamp_timeout),
    code!("agent.deadline:poll_until", poll_until),
    code!("agent.deadline:_timeouts_section", timeouts_section),
    code!("agent.deadline:_lookup_dotted", lookup_dotted),
    code!("agent.deadline:resolve_timeout", resolve_timeout),
    code!("agent.deadline:_consume_abandoned", consume_abandoned),
    code!("agent.deadline:_abandon", abandon),
    code!("agent.deadline:_run_abandon_cleanup", run_abandon_cleanup),
    code!(
        "agent.deadline:_dump_blocked_loop_diagnostics",
        dump_blocked_loop_diagnostics
    ),
    code!("agent.deadline:run_bounded_async", run_bounded_async),
    code!("agent.deadline:run_bounded_sync", run_bounded_sync),
    code!(
        "agent.deadline:_process_tree_snapshot",
        process_tree_snapshot
    ),
    code!("agent.deadline:kill_process_tree", kill_process_tree),
];
