//! `agent.relay_runtime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.relay_runtime:_Lazy.__init__`
fn lazy_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let factory = locals.take("factory");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                factory.clone(),
                Val::None,
                call(world, "threading:Lock", Args::default()).await?,
            ]),
        )
        .await?;
        world.set(&this, "_factory", part_1).await?;
        world.set(&this, "_value", part_2).await?;
        world.set(&this, "_lock", part_3).await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:_Lazy.get`
fn lazy_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "_value").await?.is_none() {
            let scope_1 = world.get(&this, "_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                if world.get(&this, "_value").await?.is_none() {
                    world
                        .set(
                            &this,
                            "_value",
                            world.call(&this, "_factory", Args::default()).await?,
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
        }
        world.get(&this, "_value").await
    })
}

/// `agent.relay_runtime:_Lazy.reset`
fn lazy_reset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "_value", Val::None).await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:_new_scope_op_executor`
fn new_scope_op_executor(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let daemonthreadpoolexecutor = world
            .look_up("agent.daemon_pool:DaemonThreadPoolExecutor")
            .await?;
        world
            .call(
                &daemonthreadpoolexecutor,
                "__call__",
                Args::default()
                    .with("max_workers", Val::Int(8))
                    .with("thread_name_prefix", text("relay-scope-op")),
            )
            .await
    })
}

/// `agent.relay_runtime:runtime_metadata`
fn runtime_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runtime_id = locals.take("runtime_id");
        let extra = locals.take("extra");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                world
                    .look_up("agent.relay_runtime:RUNTIME_SCHEMA_KEY")
                    .await?,
                world
                    .look_up("agent.relay_runtime:RUNTIME_SCHEMA_VERSION")
                    .await?,
            );
            new_1.put(
                world
                    .look_up("agent.relay_runtime:RUNTIME_INSTANCE_KEY")
                    .await?,
                runtime_id.clone(),
            );
            new_1.all(&extra, world).await?;
            new_1.done()
        })
    })
}

/// `agent.relay_runtime:_scope_input`
fn scope_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        Ok(
            if world
                .is_instance(&cwd, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&cwd, "strip", Args::default()).await?)
                    .await?
            {
                {
                    let new_1 = NewDict::default();
                    new_1.put(
                        text("cwd"),
                        world.call(&cwd, "strip", Args::default()).await?,
                    );
                    new_1.done()
                }
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `agent.relay_runtime:_run_on_daemon_thread`
fn run_on_daemon_thread(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.shared("fn");
        let name = locals.take("name");
        let timeout = locals.take("timeout");
        let timeout_message = locals.take("timeout_message");
        let outcome = Shared::of(NewDict::default().done());
        let target = world.closure(
            "agent.relay_runtime:_run_on_daemon_thread.<locals>._target",
            &[],
            run_on_daemon_thread_target,
            vec![],
            &[("fn", &fn_), ("outcome", &outcome)],
        );
        let worker = call(
            world,
            "threading:Thread",
            Args::default()
                .with("target", target.clone())
                .with("daemon", Val::Bool(true))
                .with("name", name.clone()),
        )
        .await?;
        world.call(&worker, "start", Args::default()).await?;
        world
            .call(&worker, "join", Args::new([timeout.clone()]))
            .await?;
        if world
            .is_true(&world.call(&worker, "is_alive", Args::default()).await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TimeoutError",
                    Args::new([timeout_message.clone()]),
                )
                .await?,
            )
            .await);
        }
        if contains(world, &outcome.get(), &text("error")).await? {
            return Err(raised(world, &item(world, &outcome.get(), &text("error")).await?).await);
        }
        world
            .call(&outcome.get(), "get", Args::new([text("result")]))
            .await
    })
}

/// `agent.relay_runtime:_run_on_daemon_thread.<locals>._target`
fn run_on_daemon_thread_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.shared("fn");
        let outcome = locals.shared("outcome");
        let mut done_1 = block(async {
            let new_2 = world.call(&fn_.get(), "__call__", Args::default()).await?;
            put_item(world, &outcome.get(), &text("result"), new_2).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    let new_4 = exc.clone();
                    put_item(world, &outcome.get(), &text("error"), new_4).await?;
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

/// `agent.relay_runtime:pop_relay_scope`
fn pop_relay_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let relay = locals.take("relay");
        let handle = locals.take("handle");
        let output = locals.take("output");
        let metadata = locals.take("metadata");
        let timestamp = locals.take("timestamp");
        let pop = world.get(&relay, "scope.pop").await?;
        let mut kwargs = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("output"), output.clone()]),
                    Val::tuple([text("metadata"), metadata.clone()]),
                    Val::tuple([text("timestamp"), timestamp.clone()]),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !!v.is_none() {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        };
        let mut params = Val::None;
        let mut done_6 = block(async {
            params = world
                .get(
                    &call(world, "inspect:signature", Args::new([pop.clone()])).await?,
                    "parameters",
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
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_6 = block(async {
                    params = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&params).await?
            && !({
                let mut found_13 = false;
                let mut each_15 = Each::of(
                    world,
                    &world.call(&params, "values", Args::default()).await?,
                )
                .await?;
                'search_14: while let Some(thing_16) = each_15.next(world).await? {
                    let param = thing_16;
                    if equal(
                        world,
                        &world.get(&param, "kind").await?,
                        &world.look_up("inspect:Parameter.VAR_KEYWORD").await?,
                    )
                    .await?
                    {
                        found_13 = true;
                        break 'search_14;
                    }
                }
                found_13
            })
        {
            kwargs = {
                let new_8 = NewDict::default();
                let mut each_9 =
                    Each::of(world, &world.call(&kwargs, "items", Args::default()).await?).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    let key = part_11;
                    let value = part_12;
                    if !(contains(world, &params, &key).await?) {
                        continue;
                    }
                    new_8.put(key.clone(), value.clone());
                }
                new_8.done()
            };
        }
        world
            .call(
                &pop,
                "__call__",
                Args::new([handle.clone()])
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

/// `agent.relay_runtime:_current_top`
fn current_top(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let relay = locals.take("relay");
        let get_handle = call(
            world,
            "builtins:getattr",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([relay.clone(), text("scope"), Val::None]),
                )
                .await?,
                text("get_handle"),
                Val::None,
            ]),
        )
        .await?;
        if world
            .is_true(&call(world, "builtins:callable", Args::new([get_handle.clone()])).await?)
            .await?
        {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                return Ok(Flow::Return(
                    world.call(&get_handle, "__call__", Args::default()).await?,
                ));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let top = world
            .call(&relay, "get_scope_stack", Args::default())
            .await?;
        Ok(
            if world
                .is_instance(&top, &world.name("builtins:list")?)
                .await?
            {
                if world.is_true(&top).await? {
                    item(world, &top, &Val::Int(-1)).await?
                } else {
                    Val::None
                }
            } else {
                top.clone()
            },
        )
    })
}

/// `agent.relay_runtime:_same_handle`
fn same_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let b = locals.take("b");
        if a.is_none() || b.is_none() {
            return Ok(Val::Bool(is_same(&a, &b)));
        }
        let a_uuid = call(
            world,
            "builtins:getattr",
            Args::new([a.clone(), text("uuid"), Val::None]),
        )
        .await?;
        Ok({
            let first_2 = Val::Bool(is_same(&a, &b));
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(equal(world, &a, &b).await?);
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Bool(
                            !a_uuid.is_none()
                                && (equal(
                                    world,
                                    &a_uuid,
                                    &call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([b.clone(), text("uuid"), Val::None]),
                                    )
                                    .await?,
                                )
                                .await?),
                        )
                    }
                }
            }
        })
    })
}

/// `agent.relay_runtime:_activation_requires_managed_execution`
fn activation_requires_managed_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let activation = locals.take("activation");
        let mut report = Val::None;
        let mut done_1 = block(async {
            report = call(
                world,
                "builtins:getattr",
                Args::new([activation.clone(), text("report"), Val::None]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    report = Val::None;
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
        call(
            world,
            "agent.relay_runtime:_report_requires_managed_execution",
            Args::new([report.clone()]),
        )
        .await
    })
}

/// `agent.relay_runtime:_activation_config_paths`
fn activation_config_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let activation = locals.take("activation");
        let mut paths = Val::None;
        let mut done_1 = block(async {
            paths = world
                .call(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            activation.clone(),
                            text("report"),
                            NewDict::default().done(),
                        ]),
                    )
                    .await?,
                    "get",
                    Args::new([text("config_paths")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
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
                .is_instance(&paths, &world.name("builtins:list")?)
                .await?
            {
                list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &paths).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let path = thing_5;
                        all_3.push(call(world, "builtins:str", Args::new([path.clone()])).await?);
                    }
                    all_3
                })
            } else {
                list(vec![])
            },
        )
    })
}

/// `agent.relay_runtime:_report_requires_managed_execution`
fn report_requires_managed_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let report = locals.take("report");
        let keep_enabled = world.closure(
            "agent.relay_runtime:_report_requires_managed_execution.<locals>.keep_enabled",
            &[],
            report_requires_managed_execution_keep_enabled,
            vec![],
            &[],
        );
        if !(world
            .is_instance(&report, &world.name("builtins:dict")?)
            .await?)
        {
            return world.call(&keep_enabled, "__call__", Args::default()).await;
        }
        let resolved = world
            .call(&report, "get", Args::new([text("resolved_config")]))
            .await?;
        let dynamic_plugins = world
            .call(&report, "get", Args::new([text("dynamic_plugins")]))
            .await?;
        if !(world
            .is_instance(&resolved, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_instance(&dynamic_plugins, &world.name("builtins:list")?)
                .await?)
        {
            return world.call(&keep_enabled, "__call__", Args::default()).await;
        }
        let components = world
            .call(&resolved, "get", Args::new([text("components")]))
            .await?;
        if !(world
            .is_instance(&components, &world.name("builtins:list")?)
            .await?)
        {
            return world.call(&keep_enabled, "__call__", Args::default()).await;
        }
        let mut each_1 = Each::of(world, &components).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let component = thing_2;
            if !(world
                .is_instance(&component, &world.name("builtins:dict")?)
                .await?)
            {
                return world.call(&keep_enabled, "__call__", Args::default()).await;
            }
            let enabled = world
                .call(&component, "get", Args::new([text("enabled")]))
                .await?;
            if !(world
                .is_instance(&enabled, &world.name("builtins:bool")?)
                .await?)
            {
                return world.call(&keep_enabled, "__call__", Args::default()).await;
            }
            if world.is_true(&enabled).await? {
                return Ok(Val::Bool(true));
            }
        }
        let mut each_3 = Each::of(world, &dynamic_plugins).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let plugin = thing_4;
            if !(world
                .is_instance(&plugin, &world.name("builtins:dict")?)
                .await?)
                || (!contains(world, &plugin, &text("selected")).await?)
            {
                return world.call(&keep_enabled, "__call__", Args::default()).await;
            }
            let selected = item(world, &plugin, &text("selected")).await?;
            if !(world
                .is_instance(&selected, &world.name("builtins:bool")?)
                .await?)
            {
                return world.call(&keep_enabled, "__call__", Args::default()).await;
            }
            if world.is_true(&selected).await? {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `agent.relay_runtime:_report_requires_managed_execution.<locals>.keep_enabled`
fn report_requires_managed_execution_keep_enabled(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world.call(&world.look_up("agent.relay_runtime:logger").await?, "warning", Args::new([text("Hermes could not determine whether the Relay plugin configuration is empty; keeping managed execution enabled")])).await?;
        Ok(Val::Bool(true))
    })
}

/// `agent.relay_runtime:_load_segments_config`
fn load_segments_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut on_compaction = Val::Bool(false);
        let mut max_turns = Val::Int(0);
        let mut done_1 = block(async {
            let load_user_config_effective = world
                .look_up("hermes_cli.config_effective:load_user_config_effective")
                .await?;
            let telemetry = {
                let first_2 = world
                    .call(
                        &{
                            let first_3 = world
                                .call(
                                    &world
                                        .call(
                                            &load_user_config_effective,
                                            "__call__",
                                            Args::default(),
                                        )
                                        .await?,
                                    "get",
                                    Args::new([text("gateway")]),
                                )
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("telemetry")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            let segments = {
                let first_4 = world
                    .call(&telemetry, "get", Args::new([text("session_segments")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    NewDict::default().done()
                }
            };
            on_compaction = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &segments,
                        "get",
                        Args::new([text("on_compaction"), Val::Bool(false)]),
                    )
                    .await?]),
            )
            .await?;
            let mut done_5 = block(async {
                max_turns = call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(0),
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_6 = world
                                    .call(
                                        &segments,
                                        "get",
                                        Args::new([text("max_turns"), Val::Int(0)]),
                                    )
                                    .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    Val::Int(0)
                                }
                            }]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_5 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async {
                        max_turns = Val::Int(0);
                        Ok(Flow::Next)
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
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_9 = NewDict::default();
            new_9.put(text("on_compaction"), on_compaction.clone());
            new_9.put(text("max_turns"), max_turns.clone());
            new_9.done()
        })
    })
}

/// `agent.relay_runtime:RelayOperationLease.__init__`
fn relay_operation_lease_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let runtime = locals.take("runtime");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "threading:Lock", Args::default()).await?,
                runtime.clone(),
            ]),
        )
        .await?;
        world.set(&this, "_lock", part_1).await?;
        world.set(&this, "_runtime", part_2).await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayOperationLease.run_in_session`
fn relay_operation_lease_run_in_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let callback = locals.take("callback");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.get(&this, "_runtime").await?.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("Hermes Relay operation lease is released")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_runtime").await?,
                        "_run_in_session_untracked",
                        Args::new([session.clone(), callback.clone()])
                            .all(&args_, world)
                            .await?
                            .all_named(&kwargs, world)
                            .await?,
                    )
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

/// `agent.relay_runtime:RelayOperationLease.release`
fn relay_operation_lease_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut runtime = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([world.get(&this, "_runtime").await?, Val::None]),
            )
            .await?;
            runtime = part_3;
            world.set(&this, "_runtime", part_4).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !runtime.is_none() {
            world
                .call(&runtime, "_end_operation", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration.__init__`
fn process_relay_plugin_configuration_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_owners",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_state",
                world
                    .get(
                        &world
                            .look_up("agent.relay_runtime:_RelayPluginConfigurationState")
                            .await?,
                        "UNINITIALIZED",
                    )
                    .await?,
            )
            .await?;
        world.set(&this, "_relay", Val::None).await?;
        world.set(&this, "_activation", Val::None).await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration.acquire`
fn process_relay_plugin_configuration_acquire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owner = locals.take("owner");
        let relay = locals.take("relay");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if !(world.is_true(&world.get(&this, "_owners").await?).await?) {
world.set(&this, "_state", { let first_3 = world.call(&this, "_preflight", Args::new([relay.clone()])).await?;
if world.is_true(&first_3).await? { first_3 } else { world.call(&this, "_activate", Args::new([relay.clone()])).await? } }).await?;
if is_same(&world.get(&this, "_state").await?, &world.get(&world.look_up("agent.relay_runtime:_RelayPluginConfigurationState").await?, "ACTIVE").await?) {
world.call(&world.look_up("agent.relay_runtime:logger").await?, "info", Args::new([text("The Relay plugin host is active process-wide and applies to all profiles hosted by this Hermes process. Configuration files: %s"), { let first_4 = world.call(&text("; "), "join", Args::new([call(world, "agent.relay_runtime:_activation_config_paths", Args::new([world.get(&this, "_activation").await?])).await?])).await?;
if world.is_true(&first_4).await? { first_4 } else { text("none reported") } }])).await?;
}
}
world.call(&world.get(&this, "_owners").await?, "add", Args::new([call(world, "builtins:id", Args::new([owner.clone()])).await?])).await?;
return Ok(Flow::Return(world.get(&this, "_state").await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration._activate`
fn process_relay_plugin_configuration_activate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let relay = locals.take("relay");
        let mut done_1 = block(async {
            if !(world
                .is_true(
                    &world
                        .call(&this, "_initialize", Args::new([relay.clone()]))
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(
                    world
                        .get(
                            &world
                                .look_up("agent.relay_runtime:_RelayPluginConfigurationState")
                                .await?,
                            "DISABLED",
                        )
                        .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
world.set(&this, "_activation", Val::None).await?;
if world.is_true(&call(world, "agent.relay_runtime:_is_relay_host_conflict", Args::new([exc.clone()])).await?).await? {
world.call(&world.look_up("agent.relay_runtime:logger").await?, "warning", Args::new([text("A process-global Relay plugin configuration is already active outside Hermes native ownership; leaving it unchanged and disabling Hermes-managed Relay middleware for this process")])).await?;
return Ok(Flow::Return(world.get(&world.look_up("agent.relay_runtime:_RelayPluginConfigurationState").await?, "FOREIGN").await?));
}
world.call(&world.look_up("agent.relay_runtime:logger").await?, "warning", Args::new([text("Hermes Relay plugin initialization failed: %s"), exc.clone()]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(world.get(&world.look_up("agent.relay_runtime:_RelayPluginConfigurationState").await?, "FAILED").await?));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.set(&this, "_relay", relay.clone()).await?;
        world
            .get(
                &world
                    .look_up("agent.relay_runtime:_RelayPluginConfigurationState")
                    .await?,
                "ACTIVE",
            )
            .await
    })
}

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration._preflight`
fn process_relay_plugin_configuration_preflight(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if (!world.get(&this, "_relay").await?.is_none())
            && !(world
                .is_true(&world.call(&this, "_clear_active", Args::default()).await?)
                .await?)
        {
            world.call(&world.look_up("agent.relay_runtime:logger").await?, "warning", Args::new([text("Hermes Relay plugin cleanup is still pending; refusing to replace the process-global configuration")])).await?;
            return world
                .get(
                    &world
                        .look_up("agent.relay_runtime:_RelayPluginConfigurationState")
                        .await?,
                    "FAILED",
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration._initialize`
fn process_relay_plugin_configuration_initialize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let relay = locals.take("relay");
        let config_path = call(
            world,
            "agent.relay_runtime:_configured_plugin_inputs",
            Args::default(),
        )
        .await?;
        let activation = call(
            world,
            "agent.relay_runtime:_resolve_plugin_awaitable",
            Args::new([world
                .call(
                    &world.get(&relay, "plugin").await?,
                    "initialize",
                    Args::new([NewDict::default().done()])
                        .with("additional_plugins_toml", config_path.clone()),
                )
                .await?]),
        )
        .await?;
        if activation.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text(
                        "NeMo Relay plugin initialization returned no activation handle",
                    )]),
                )
                .await?,
            )
            .await);
        }
        world.set(&this, "_activation", activation.clone()).await?;
        world.set(&this, "_relay", relay.clone()).await?;
        call(
            world,
            "agent.relay_runtime:_activation_requires_managed_execution",
            Args::new([activation.clone()]),
        )
        .await
    })
}

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration.release`
fn process_relay_plugin_configuration_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owner = locals.take("owner");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(
                world,
                &world.get(&this, "_owners").await?,
                &call(world, "builtins:id", Args::new([owner.clone()])).await?,
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this, "_owners").await?,
                        "remove",
                        Args::new([call(world, "builtins:id", Args::new([owner.clone()])).await?]),
                    )
                    .await?;
                world
                    .call(&this, "retry_pending_cleanup", Args::default())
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

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration.reset_for_tests`
fn process_relay_plugin_configuration_reset_for_tests(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_owners").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(&this, "retry_pending_cleanup", Args::default())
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

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration.retry_pending_cleanup`
fn process_relay_plugin_configuration_retry_pending_cleanup(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !(world.is_true(&world.get(&this, "_owners").await?).await?)
                && world
                    .is_true(&world.call(&this, "_clear_active", Args::default()).await?)
                    .await?
            {
                world
                    .set(
                        &this,
                        "_state",
                        world
                            .get(
                                &world
                                    .look_up("agent.relay_runtime:_RelayPluginConfigurationState")
                                    .await?,
                                "UNINITIALIZED",
                            )
                            .await?,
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

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration._clear_active`
fn process_relay_plugin_configuration_clear_active(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&this, "_relay").await?,
                world.get(&this, "_activation").await?,
            ]),
        )
        .await?;
        let relay = Shared::of(part_1);
        let activation = Shared::of(part_2);
        if relay.get().is_none() {
            return Ok(Val::Bool(true));
        }
        let close_configuration = world.closure("agent.relay_runtime:_ProcessRelayPluginConfiguration._clear_active.<locals>.close_configuration", &[], process_relay_plugin_configuration_clear_active_close_configuration, vec![], &[("activation", &activation)]);
        let mut each_3 = Each::of(world, &Val::tuple([Val::tuple([text("subscriber flush"), world.closure("agent.relay_runtime:_ProcessRelayPluginConfiguration._clear_active.<locals>.<lambda>", &[], process_relay_plugin_configuration_clear_active_lambda, vec![], &[("relay", &relay)])]), Val::tuple([text("configuration cleanup"), close_configuration.clone()])])).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let what = part_5;
            let step = part_6;
            let mut done_7 = block(async {
                world.call(&step, "__call__", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    done_7 = block(async {
                        world
                            .call(
                                &world.look_up("agent.relay_runtime:logger").await?,
                                "warning",
                                Args::new([text("Hermes Relay plugin %s failed"), what.clone()])
                                    .with("exc_info", error_8.clone()),
                            )
                            .await?;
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
        }
        let value_9 = Val::None;
        world.set(&this, "_relay", value_9.clone()).await?;
        world.set(&this, "_activation", value_9.clone()).await?;
        Ok(Val::Bool(true))
    })
}

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration._clear_active.<locals>.close_configuration`
fn process_relay_plugin_configuration_clear_active_close_configuration(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let activation = locals.shared("activation");
        let mut close = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([{
                        close = call(
                            world,
                            "builtins:getattr",
                            Args::new([activation.get(), text("close"), Val::None]),
                        )
                        .await?;
                        close.clone()
                    }]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "agent.relay_runtime:_resolve_plugin_awaitable",
                Args::new([world.call(&close, "__call__", Args::default()).await?]),
            )
            .await;
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:RuntimeError",
                Args::new([text("NeMo Relay plugin activation has no close method")]),
            )
            .await?,
        )
        .await);
    })
}

/// `agent.relay_runtime:_ProcessRelayPluginConfiguration._clear_active.<locals>.<lambda>`
fn process_relay_plugin_configuration_clear_active_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let relay = locals.shared("relay");
        Ok(call(
            world,
            "agent.relay_runtime:_resolve_plugin_awaitable",
            Args::new([world
                .call(
                    &world.get(&relay.get(), "subscribers").await?,
                    "flush_async",
                    Args::default(),
                )
                .await?]),
        )
        .await?)
    })
}

/// `agent.relay_runtime:RelayRuntime.__init__`
fn relay_runtime_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let relay = locals.take("relay");
        let profile_key = locals.take("profile_key");
        world
            .set(&this, "relay", {
                let first_1 = relay.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "agent.relay_runtime:_load_nemo_relay",
                        Args::default(),
                    )
                    .await?
                }
            })
            .await?;
        world
            .set(&this, "profile_key", {
                let first_2 = profile_key.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    call(
                        world,
                        "agent.relay_runtime:current_profile_key",
                        Args::default(),
                    )
                    .await?
                }
            })
            .await?;
        world
            .set(
                &this,
                "runtime_id",
                world
                    .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                    .await?,
            )
            .await?;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                call(world, "threading:RLock", Args::default()).await?,
                call(world, "threading:RLock", Args::default()).await?,
            ]),
        )
        .await?;
        world.set(&this, "_sessions_lock", part_3).await?;
        world
            .set(&this, "_execution_consumers_lock", part_4)
            .await?;
        world
            .set(&this, "_sessions", NewDict::default().done())
            .await?;
        world
            .set(&this, "_subagent_parents", NewDict::default().done())
            .await?;
        world
            .set(&this, "_subagent_parent_handles", NewDict::default().done())
            .await?;
        world
            .set(
                &this,
                "_execution_consumers",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_deferred_scope_outputs", NewDict::default().done())
            .await?;
        world
            .set(
                &this,
                "_deferred_scope_outputs_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        let value_5 = Val::Bool(false);
        world.set(&this, "_closing", value_5.clone()).await?;
        world
            .set(&this, "_shutdown_started", value_5.clone())
            .await?;
        let [part_6, part_7] = unpack(
            world,
            &Val::tuple([
                call(world, "threading:Event", Args::default()).await?,
                call(world, "threading:Event", Args::default()).await?,
            ]),
        )
        .await?;
        world.set(&this, "_shutdown_complete", part_6).await?;
        world.set(&this, "_operations_idle", part_7).await?;
        world
            .call(
                &world.get(&this, "_operations_idle").await?,
                "set",
                Args::default(),
            )
            .await?;
        world.set(&this, "_active_operations", Val::Int(0)).await?;
        world
            .set(
                &this,
                "_plugin_configuration_state",
                world
                    .call(
                        &world
                            .look_up("agent.relay_runtime:_PLUGIN_CONFIGURATION")
                            .await?,
                        "acquire",
                        Args::new([this.clone(), world.get(&this, "relay").await?]),
                    )
                    .await?,
            )
            .await?;
        world
            .set(&this, "_plugin_configuration_registered", Val::Bool(true))
            .await?;
        if world
            .is_true(
                &world
                    .call(&this, "_plugins_active", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "retain_managed_execution",
                    Args::new([world
                        .look_up("agent.relay_runtime:RELAY_PLUGINS_EXECUTION_CONSUMER")
                        .await?]),
                )
                .await?;
        }
        call(
            world,
            "atexit:register",
            Args::new([world.get(&this, "shutdown").await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayRuntime._plugins_active`
fn relay_runtime_plugins_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(is_same(
            &world.get(&this, "_plugin_configuration_state").await?,
            &world
                .get(
                    &world
                        .look_up("agent.relay_runtime:_RelayPluginConfigurationState")
                        .await?,
                    "ACTIVE",
                )
                .await?,
        )))
    })
}

/// `agent.relay_runtime:RelayRuntime.defer_scope_output`
fn relay_runtime_defer_scope_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handle = locals.take("handle");
        let output = locals.take("output");
        let key = call(
            world,
            "builtins:getattr",
            Args::new([handle.clone(), text("uuid"), Val::None]),
        )
        .await?;
        if !key.is_none() {
            let scope_1 = world.get(&this, "_deferred_scope_outputs_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let new_3 = output.clone();
                put_item(
                    world,
                    &world.get(&this, "_deferred_scope_outputs").await?,
                    &call(world, "builtins:str", Args::new([key.clone()])).await?,
                    new_3,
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
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayRuntime._take_deferred_scope_output`
fn relay_runtime_take_deferred_scope_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handle = locals.take("handle");
        let key = call(
            world,
            "builtins:getattr",
            Args::new([handle.clone(), text("uuid"), Val::None]),
        )
        .await?;
        if key.is_none() {
            return Ok(Val::None);
        }
        let scope_1 = world.get(&this, "_deferred_scope_outputs_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_deferred_scope_outputs").await?,
                        "pop",
                        Args::new([
                            call(world, "builtins:str", Args::new([key.clone()])).await?,
                            Val::None,
                        ]),
                    )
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

/// `agent.relay_runtime:RelayRuntime.retain_managed_execution`
fn relay_runtime_retain_managed_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let consumer = locals.take("consumer");
        if !world.is_true(&consumer).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Relay managed-execution consumer must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        let scope_1 = world.get(&this, "_execution_consumers_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_execution_consumers").await?,
                    "add",
                    Args::new([consumer.clone()]),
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

/// `agent.relay_runtime:RelayRuntime.release_managed_execution`
fn relay_runtime_release_managed_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let consumer = locals.take("consumer");
        let scope_1 = world.get(&this, "_execution_consumers_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_execution_consumers").await?,
                    "discard",
                    Args::new([consumer.clone()]),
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

/// `agent.relay_runtime:RelayRuntime.managed_execution_enabled`
fn relay_runtime_managed_execution_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_execution_consumers_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "_execution_consumers").await?]),
                )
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

/// `agent.relay_runtime:RelayRuntime._open_session_scope`
fn relay_runtime_open_session_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let scope_metadata = locals.take("scope_metadata");
        let resolve_parent = locals.take("resolve_parent");
        let exit_fallback = locals.take("exit_fallback");
        let push_kwargs = locals.take("push_kwargs");
        let mut parent_handle = Val::None;
        if world
            .is_true(&world.get(&session, "parent_session_id").await?)
            .await?
        {
            let scope_1 = world.get(&this, "_sessions_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                parent_handle = world
                    .call(
                        &world.get(&this, "_subagent_parent_handles").await?,
                        "get",
                        Args::new([world.get(&session, "session_id").await?]),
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
            if parent_handle.is_none() && world.is_true(&resolve_parent).await? {
                let parent = world
                    .call(
                        &this,
                        "ensure_session",
                        Args::new([{
                            let new_3 = NewDict::default();
                            new_3.put(
                                text("session_id"),
                                world.get(&session, "parent_session_id").await?,
                            );
                            new_3.done()
                        }]),
                    )
                    .await?;
                if !parent.is_none() {
                    parent_handle = world.get(&parent, "handle").await?;
                }
            }
            put_item(
                world,
                &scope_metadata,
                &text("nemo_relay_scope_role"),
                text("subagent"),
            )
            .await?;
        }
        let context = call(world, "contextvars:Context", Args::default()).await?;
        let args_ = Val::tuple([
            world.get(&this, "relay.scope.push").await?,
            world.look_up("agent.relay_runtime:SESSION_SCOPE").await?,
            world.get(&this, "relay.ScopeType.Agent").await?,
        ]);
        world
            .call(
                &push_kwargs,
                "update",
                Args::default()
                    .with("handle", parent_handle.clone())
                    .with("metadata", scope_metadata.clone())
                    .with(
                        "input",
                        call(
                            world,
                            "agent.relay_runtime:_scope_input",
                            Args::new([world.get(&session, "cwd").await?]),
                        )
                        .await?,
                    ),
            )
            .await?;
        let mut future = Val::None;
        let mut done_4 = block(async {
            future = world
                .call(
                    &call(
                        world,
                        "agent.relay_runtime:_scope_op_executor",
                        Args::default(),
                    )
                    .await?,
                    "submit",
                    Args::new([world.get(&context, "run").await?])
                        .all(&args_, world)
                        .await?
                        .all_named(&push_kwargs, world)
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:RuntimeError")?).await? {
                done_4 = block(async {
                    if !world.is_true(&exit_fallback).await? {
                        return Err(error_5.clone());
                    }
                    world
                        .set(
                            &session,
                            "handle",
                            world
                                .call(
                                    &context,
                                    "run",
                                    Args::default()
                                        .all(&args_, world)
                                        .await?
                                        .all_named(&push_kwargs, world)
                                        .await?,
                                )
                                .await?,
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_4, Ok(Flow::Next)) {
            done_4 = block(async {
                world
                    .set(
                        &session,
                        "handle",
                        world
                            .call(
                                &future,
                                "result",
                                Args::default().with(
                                    "timeout",
                                    world
                                        .look_up("agent.relay_runtime:SCOPE_OP_TIMEOUT")
                                        .await?,
                                ),
                            )
                            .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.set(&session, "context", context.clone()).await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayRuntime.ensure_session`
fn relay_runtime_ensure_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let data = locals.take("data");
        let metadata = locals.take("metadata");
        let cwd = locals.take("cwd");
        let session_id = call(
            world,
            "agent.relay_runtime:_session_id",
            Args::new([event.clone()]),
        )
        .await?;
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let mut session = Val::None;
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&this, "_closing").await?).await? {
                return Ok(Flow::Return(Val::None));
            }
            session = world
                .call(
                    &world.get(&this, "_sessions").await?,
                    "get",
                    Args::new([session_id.clone()]),
                )
                .await?;
            if session.is_none() {
                let value_3 = call(
                    world,
                    "agent.relay_runtime:RelaySession",
                    Args::default().with("session_id", session_id.clone()).with(
                        "parent_session_id",
                        world
                            .call(
                                &world.get(&this, "_subagent_parents").await?,
                                "get",
                                Args::new([session_id.clone(), text("")]),
                            )
                            .await?,
                    ),
                )
                .await?;
                session = value_3.clone();
                let new_4 = value_3.clone();
                put_item(
                    world,
                    &world.get(&this, "_sessions").await?,
                    &session_id,
                    new_4,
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
        let scope_5 = world.get(&session, "lock").await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            if world
                .is_true(&world.get(&session, "closing").await?)
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            if !cwd.is_none() {
                world
                    .set(
                        &session,
                        "cwd",
                        world
                            .call(
                                &call(
                                    world,
                                    "agent.relay_runtime:_scope_input",
                                    Args::new([cwd.clone()]),
                                )
                                .await?,
                                "get",
                                Args::new([text("cwd"), text("")]),
                            )
                            .await?,
                    )
                    .await?;
            }
            if world.get(&session, "handle").await?.is_none() {
                world
                    .call(
                        &this,
                        "_open_session_scope",
                        Args::new([session.clone(), {
                            let new_7 = NewDict::default();
                            new_7
                                .all(
                                    &{
                                        let first_8 = metadata.clone();
                                        if world.is_true(&first_8).await? {
                                            first_8
                                        } else {
                                            NewDict::default().done()
                                        }
                                    },
                                    world,
                                )
                                .await?;
                            new_7
                                .all(
                                    &call(
                                        world,
                                        "agent.relay_runtime:runtime_metadata",
                                        Args::new([world.get(&this, "runtime_id").await?]),
                                    )
                                    .await?,
                                    world,
                                )
                                .await?;
                            new_7.done()
                        }])
                        .with("resolve_parent", Val::Bool(true))
                        .with("data", data.clone())
                        .with("exit_fallback", Val::Bool(true)),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(session.clone())
    })
}

/// `agent.relay_runtime:RelayRuntime.rotate_session_scope`
fn relay_runtime_rotate_session_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let reason = locals.take("reason");
        let scope_1 = world.get(&session, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if world.is_true(&world.get(&session, "closing").await?).await? || (world.get(&session, "handle").await?.is_none()) {
return Ok(Flow::Return(Val::None));
}
let old_handle = world.get(&session, "handle").await?;
let own_3 = session.clone();
let new = change(world, Op::Add, &world.get(&own_3, "segment").await?, &Val::Int(1)).await?;
world.set(&own_3, "segment", new).await?;
world.set(&session, "segment_turns", Val::Int(0)).await?;
world.set(&session, "rotate_pending", Val::Bool(false)).await?;
let mut done_4 = block(async {
world.call(&this, "run_in_session", Args::new([session.clone(), world.get(&this, "relay.scope.pop").await?, old_handle.clone()]).with("output", { let new_5 = NewDict::default();
new_5.put(text("hermes.session.segment_reason"), reason.clone());
new_5.done() }).with("metadata", call(world, "agent.relay_runtime:runtime_metadata", Args::new([world.get(&this, "runtime_id").await?])).await?).with("timeout", world.look_up("agent.relay_runtime:SCOPE_OP_TIMEOUT").await?)).await?;
Ok(Flow::Next)
}).await;
if let Err(error_6) = &done_4 {
let error_6 = error_6.clone();
if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
done_4 = block(async {
world.call(&world.look_up("agent.relay_runtime:logger").await?, "warning", Args::new([text("Hermes Relay segment close failed (session=%s segment=%d); abandoning the old segment span"), world.get(&session, "session_id").await?, op(world, Op::Sub, &world.get(&session, "segment").await?, &Val::Int(1)).await?]).with("exc_info", error_6.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
match done_4? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let scope_metadata = call(world, "agent.relay_runtime:runtime_metadata", Args::new([world.get(&this, "runtime_id").await?]).all_named(&{ let new_7 = NewDict::default();
new_7.put(text("hermes.session.segment"), world.get(&session, "segment").await?);
new_7.put(text("hermes.session.segment_reason"), reason.clone());
new_7.done() }, world).await?).await?;
let mut done_8 = block(async {
world.call(&this, "_open_session_scope", Args::new([session.clone(), scope_metadata.clone()]).with("resolve_parent", Val::Bool(false))).await?;
Ok(Flow::Next)
}).await;
if let Err(error_9) = &done_8 {
let error_9 = error_9.clone();
if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
done_8 = block(async {
world.call(&world.look_up("agent.relay_runtime:logger").await?, "warning", Args::new([text("Hermes Relay segment open failed (session=%s segment=%d); keeping the prior scope handle"), world.get(&session, "session_id").await?, world.get(&session, "segment").await?]).with("exc_info", error_9.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
match done_8? {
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

/// `agent.relay_runtime:RelayRuntime.register_subagent`
fn relay_runtime_register_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let metadata = locals.take("metadata");
        let cwd = locals.take("cwd");
        let parent_session_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&event, "get", Args::new([text("parent_session_id")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let child_session_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = world
                    .call(&event, "get", Args::new([text("child_session_id")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !world.is_true(&parent_session_id).await?
            || !world.is_true(&child_session_id).await?
            || (equal(world, &parent_session_id, &child_session_id).await?)
        {
            return Ok(Val::None);
        }
        let parent = world
            .call(
                &this,
                "ensure_session",
                Args::new([{
                    let new_3 = NewDict::default();
                    new_3.put(text("session_id"), parent_session_id.clone());
                    new_3.done()
                }]),
            )
            .await?;
        let mut parent_handle = if parent.is_none() {
            Val::None
        } else {
            world.get(&parent, "handle").await?
        };
        let turn = call(
            world,
            "agent.relay_runtime:active_turn",
            Args::new([parent_session_id.clone()]),
        )
        .await?;
        if !turn.is_none()
            && (!world.get(&turn, "handle").await?.is_none())
            && (is_same(&world.get(&turn, "lease.host").await?, &this))
        {
            parent_handle = world.get(&turn, "handle").await?;
        }
        let scope_4 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            if world.is_true(&world.get(&this, "_closing").await?).await? {
                return Ok(Flow::Return(Val::None));
            }
            let new_6 = parent_session_id.clone();
            put_item(
                world,
                &world.get(&this, "_subagent_parents").await?,
                &child_session_id,
                new_6,
            )
            .await?;
            if !parent_handle.is_none() {
                let new_7 = parent_handle.clone();
                put_item(
                    world,
                    &world.get(&this, "_subagent_parent_handles").await?,
                    &child_session_id,
                    new_7,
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
        world
            .call(
                &this,
                "ensure_session",
                Args::new([{
                    let new_8 = NewDict::default();
                    new_8.put(text("session_id"), child_session_id.clone());
                    new_8.done()
                }])
                .with("metadata", metadata.clone())
                .with("cwd", cwd.clone()),
            )
            .await
    })
}

/// `agent.relay_runtime:RelayRuntime.unregister_subagent`
fn relay_runtime_unregister_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let child_session_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&event, "get", Args::new([text("child_session_id")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if world.is_true(&child_session_id).await? {
            world
                .call(
                    &this,
                    "close_session",
                    Args::new([{
                        let new_2 = NewDict::default();
                        new_2.put(text("session_id"), child_session_id.clone());
                        new_2.done()
                    }]),
                )
                .await?;
            world
                .call(
                    &this,
                    "_forget_subagent",
                    Args::new([child_session_id.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayRuntime._forget_subagent`
fn relay_runtime_forget_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_subagent_parents").await?,
                    "pop",
                    Args::new([session_id.clone(), Val::None]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_subagent_parent_handles").await?,
                    "pop",
                    Args::new([session_id.clone(), Val::None]),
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

/// `agent.relay_runtime:RelayRuntime._lookup`
fn relay_runtime_lookup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_sessions").await?,
                        "get",
                        Args::new([session_id.clone()]),
                    )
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

/// `agent.relay_runtime:RelayRuntime.get_session`
fn relay_runtime_get_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut session = Val::None;
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            session = if world.is_true(&world.get(&this, "_closing").await?).await? {
                Val::None
            } else {
                world
                    .call(
                        &world.get(&this, "_sessions").await?,
                        "get",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 = session_id.clone();
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?]),
                    )
                    .await?
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if session.is_none() {
            return Ok(Val::None);
        }
        let scope_4 = world.get(&session, "lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            return Ok(Flow::Return(
                if world
                    .is_true(&world.get(&session, "closing").await?)
                    .await?
                {
                    Val::None
                } else {
                    session.clone()
                },
            ));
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

/// `agent.relay_runtime:RelayRuntime._session_context`
fn relay_runtime_session_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let allow_closing = locals.take("allow_closing");
        let mut relay_context = Val::None;
        let scope_1 = world.get(&session, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&world.get(&session, "closing").await?)
                .await?
                && !world.is_true(&allow_closing).await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("Hermes Relay session is closing")]),
                    )
                    .await?,
                )
                .await);
            }
            if (world.get(&session, "context").await?.is_none())
                || (world.get(&session, "handle").await?.is_none())
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("Hermes Relay session context is unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
            relay_context = world
                .call(
                    &world.get(&session, "context").await?,
                    "copy",
                    Args::default(),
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
        let context = call(world, "contextvars:copy_context", Args::default()).await?;
        let mut each_3 = Each::of(
            world,
            &world.call(&relay_context, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let variable = part_5;
            let value = part_6;
            world
                .call(
                    &context,
                    "run",
                    Args::new([world.get(&variable, "set").await?, value.clone()]),
                )
                .await?;
        }
        Ok(context.clone())
    })
}

/// `agent.relay_runtime:RelayRuntime.run_in_session`
fn relay_runtime_run_in_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let callback = locals.take("callback");
        let args_ = locals.take("args");
        let allow_closing = locals.take("allow_closing");
        let timeout = locals.take("timeout");
        let kwargs = locals.take("kwargs");
        let scope_1 = world.call(&this, "_operation", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &this,
                        "_run_in_session_untracked",
                        Args::new([session.clone(), callback.clone()])
                            .all(&args_, world)
                            .await?
                            .with("allow_closing", allow_closing.clone())
                            .with("timeout", timeout.clone())
                            .all_named(&kwargs, world)
                            .await?,
                    )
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

/// `agent.relay_runtime:RelayRuntime._run_in_session_untracked`
fn relay_runtime_run_in_session_untracked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let session = locals.take("session");
        let callback = locals.shared("callback");
        let args_ = locals.shared("args");
        let allow_closing = locals.take("allow_closing");
        let timeout = locals.take("timeout");
        let kwargs = locals.shared("kwargs");
        let context = Shared::of(
            world
                .call(
                    &this.get(),
                    "_session_context",
                    Args::new([session.clone()]).with("allow_closing", allow_closing.clone()),
                )
                .await?,
        );
        let invoke = Shared::of(world.closure(
            "agent.relay_runtime:RelayRuntime._run_in_session_untracked.<locals>.invoke",
            &[],
            relay_runtime_run_in_session_untracked_invoke,
            vec![],
            &[
                ("args", &args_),
                ("callback", &callback),
                ("kwargs", &kwargs),
                ("self", &this),
            ],
        ));
        if timeout.is_none() {
            return world
                .call(&context.get(), "run", Args::new([invoke.get()]))
                .await;
        }
        let exceeded = {
            let mut shown_1 = String::new();
            shown_1.push_str("Relay scope operation exceeded ");
            shown_1 += &shown(world, &timeout, ' ', "").await?;
            shown_1.push_str("s");
            Val::from(shown_1)
        };
        let mut future = Val::None;
        let mut done_2 = block(async {
            future = world
                .call(
                    &call(
                        world,
                        "agent.relay_runtime:_scope_op_executor",
                        Args::default(),
                    )
                    .await?,
                    "submit",
                    Args::new([world.get(&context.get(), "run").await?, invoke.get()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:RuntimeError")?).await? {
                done_2 = block(async {
return Ok(Flow::Return(call(world, "agent.relay_runtime:_run_on_daemon_thread", Args::new([world.closure("agent.relay_runtime:RelayRuntime._run_in_session_untracked.<locals>.<lambda>", &[], relay_runtime_run_in_session_untracked_lambda, vec![], &[("context", &context), ("invoke", &invoke)])]).with("name", text("relay-scope-op-exit")).with("timeout", timeout.clone()).with("timeout_message", { let mut shown_4 = String::new();
shown_4 += &shown(world, &exceeded, ' ', "").await?;
shown_4.push_str(" during interpreter shutdown; abandoning the native call so process exit can proceed");
Val::from(shown_4) })).await?));
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_5 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &future,
                        "result",
                        Args::default().with("timeout", timeout.clone()),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &world
                    .look_up("agent.relay_runtime:FuturesTimeoutError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_6.clone());
                done_5 = block(async {
return Err(raised_from(world, &call(world, "builtins:TimeoutError", Args::new([{ let mut shown_7 = String::new();
shown_7 += &shown(world, &exceeded, ' ', "").await?;
shown_7.push_str(" (session=");
shown_7 += &shown(world, &world.get(&session, "session_id").await?, ' ', "").await?;
shown_7.push_str("); abandoning the native call so the agent can continue — the span for this scope is lost");
Val::from(shown_7) }])).await?, &exc).await);
}).await;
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

/// `agent.relay_runtime:RelayRuntime._run_in_session_untracked.<locals>.invoke`
fn relay_runtime_run_in_session_untracked_invoke(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.shared("args");
        let callback = locals.shared("callback");
        let kwargs = locals.shared("kwargs");
        let this = locals.shared("self");
        world
            .call(
                &world.get(&this.get(), "relay").await?,
                "get_scope_stack",
                Args::default(),
            )
            .await?;
        world
            .call(
                &callback.get(),
                "__call__",
                Args::default()
                    .all(&args_.get(), world)
                    .await?
                    .all_named(&kwargs.get(), world)
                    .await?,
            )
            .await
    })
}

/// `agent.relay_runtime:RelayRuntime._run_in_session_untracked.<locals>.<lambda>`
fn relay_runtime_run_in_session_untracked_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let context = locals.shared("context");
        let invoke = locals.shared("invoke");
        Ok(world
            .call(&context.get(), "run", Args::new([invoke.get()]))
            .await?)
    })
}

/// `agent.relay_runtime:RelayRuntime.run_in_session_async`
fn relay_runtime_run_in_session_async(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let session = locals.take("session");
        let callback = locals.shared("callback");
        let args_ = locals.shared("args");
        let allow_closing = locals.take("allow_closing");
        let kwargs = locals.shared("kwargs");
        let scope_1 = world
            .call(&this.get(), "_operation", Args::default())
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let context = world
                .call(
                    &this.get(),
                    "_session_context",
                    Args::new([session.clone()]).with("allow_closing", allow_closing.clone()),
                )
                .await?;
            let invoke = world.closure(
                "agent.relay_runtime:RelayRuntime.run_in_session_async.<locals>.invoke",
                &["async"],
                relay_runtime_run_in_session_async_invoke,
                vec![],
                &[
                    ("args", &args_),
                    ("callback", &callback),
                    ("kwargs", &kwargs),
                    ("self", &this),
                ],
            );
            return Ok(Flow::Return(
                world
                    .wait(
                        world
                            .call(
                                &context,
                                "run",
                                Args::new([
                                    world.look_up("asyncio:create_task").await?,
                                    world.call(&invoke, "__call__", Args::default()).await?,
                                ]),
                            )
                            .await?,
                    )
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

/// `agent.relay_runtime:RelayRuntime.run_in_session_async.<locals>.invoke`
fn relay_runtime_run_in_session_async_invoke(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.shared("args");
        let callback = locals.shared("callback");
        let kwargs = locals.shared("kwargs");
        let this = locals.shared("self");
        world
            .call(
                &world.get(&this.get(), "relay").await?,
                "get_scope_stack",
                Args::default(),
            )
            .await?;
        let result = world
            .call(
                &callback.get(),
                "__call__",
                Args::default()
                    .all(&args_.get(), world)
                    .await?
                    .all_named(&kwargs.get(), world)
                    .await?,
            )
            .await?;
        Ok(
            if world
                .is_true(&call(world, "inspect:isawaitable", Args::new([result.clone()])).await?)
                .await?
            {
                world.wait(result.clone()).await?
            } else {
                result.clone()
            },
        )
    })
}

/// `agent.relay_runtime:RelayRuntime._begin_operation`
fn relay_runtime_begin_operation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&this, "_closing").await?).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("Hermes Relay runtime is shutting down")]),
                    )
                    .await?,
                )
                .await);
            }
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_3, "_active_operations").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "_active_operations", new).await?;
            world
                .call(
                    &world.get(&this, "_operations_idle").await?,
                    "clear",
                    Args::default(),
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

/// `agent.relay_runtime:RelayRuntime._end_operation`
fn relay_runtime_end_operation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Sub,
                &world.get(&own_3, "_active_operations").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "_active_operations", new).await?;
            if equal(
                world,
                &world.get(&this, "_active_operations").await?,
                &Val::Int(0),
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this, "_operations_idle").await?,
                        "set",
                        Args::default(),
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

/// `agent.relay_runtime:RelayRuntime._operation`
fn relay_runtime_operation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_begin_operation", Args::default())
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world.call(&this, "_end_operation", Args::default()).await?;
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

/// `agent.relay_runtime:RelayRuntime.acquire_operation_lease`
fn relay_runtime_acquire_operation_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_begin_operation", Args::default())
            .await?;
        call(
            world,
            "agent.relay_runtime:RelayOperationLease",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `agent.relay_runtime:RelayRuntime.apply_tool_request_intercepts`
fn relay_runtime_apply_tool_request_intercepts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let request_intercepts = call(
            world,
            "builtins:getattr",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([world.get(&this, "relay").await?, text("tools"), Val::None]),
                )
                .await?,
                text("request_intercepts"),
                Val::None,
            ]),
        )
        .await?;
        let managed = {
            let first_1 = world
                .call(&this, "managed_execution_enabled", Args::default())
                .await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:callable",
                    Args::new([request_intercepts.clone()]),
                )
                .await?
            } else {
                first_1
            }
        };
        let session = if world.is_true(&managed).await? {
            world
                .call(
                    &this,
                    "ensure_session",
                    Args::new([{
                        let new_2 = NewDict::default();
                        new_2.put(text("session_id"), session_id.clone());
                        new_2.done()
                    }]),
                )
                .await?
        } else {
            Val::None
        };
        if session.is_none() {
            return Ok(args_.clone());
        }
        let result = world
            .call(
                &this,
                "run_in_session",
                Args::new([
                    session.clone(),
                    request_intercepts.clone(),
                    tool_name.clone(),
                    args_.clone(),
                ]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&result, &world.name("builtins:dict")?)
                .await?
            {
                result.clone()
            } else {
                args_.clone()
            },
        )
    })
}

/// `agent.relay_runtime:RelayRuntime._pop_with_drain`
fn relay_runtime_pop_with_drain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handle = locals.take("handle");
        let output = locals.take("output");
        let metadata = locals.take("metadata");
        let session_root = locals.take("session_root");
        let drain_limit = locals.take("drain_limit");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "agent.relay_runtime:pop_relay_scope",
                Args::new([world.get(&this, "relay").await?, handle.clone()])
                    .with("output", output.clone())
                    .with("metadata", metadata.clone()),
            )
            .await?;
            return Ok(Flow::Return(Val::None));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut drained = Val::Int(0);
        let mut orphan_output = Val::None;
        let mut each_3 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([drain_limit.clone()])).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let _unused = thing_4;
            let top = call(
                world,
                "agent.relay_runtime:_current_top",
                Args::new([world.get(&this, "relay").await?]),
            )
            .await?;
            if top.is_none()
                || world
                    .is_true(
                        &call(
                            world,
                            "agent.relay_runtime:_same_handle",
                            Args::new([top.clone(), handle.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                break;
            }
            if !session_root.is_none()
                && world
                    .is_true(
                        &call(
                            world,
                            "agent.relay_runtime:_same_handle",
                            Args::new([top.clone(), session_root.clone()]),
                        )
                        .await?,
                    )
                    .await?
                && (!is_same(&handle, &session_root))
            {
                break;
            }
            let mut done_5 = block(async {
                orphan_output = {
                    let first_7 = world
                        .call(
                            &this,
                            "_take_deferred_scope_output",
                            Args::new([top.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        {
                            let new_6 = NewDict::default();
                            new_6.put(text("outcome"), text("cancelled"));
                            new_6.put(text("hermes.orphan_drain"), Val::Bool(true));
                            new_6.done()
                        }
                    }
                };
                call(
                    world,
                    "agent.relay_runtime:pop_relay_scope",
                    Args::new([world.get(&this, "relay").await?, top.clone()])
                        .with("output", orphan_output.clone())
                        .with("metadata", metadata.clone()),
                )
                .await?;
                drained = change(world, Op::Add, &drained, &Val::Int(1)).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_5 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("agent.relay_runtime:logger").await?,
                                "warning",
                                Args::new([text("Hermes Relay orphaned scope drain failed")])
                                    .with("exc_info", error_8.clone()),
                            )
                            .await?;
                        return Ok(Flow::Break);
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
        if world.is_true(&drained).await? {
            world
                .call(
                    &world.look_up("agent.relay_runtime:logger").await?,
                    "warning",
                    Args::new([
                        text("Hermes Relay drained %d orphaned scope(s) before closing %s"),
                        drained.clone(),
                        handle.clone(),
                    ]),
                )
                .await?;
        }
        let mut done_9 = block(async {
            call(
                world,
                "agent.relay_runtime:pop_relay_scope",
                Args::new([world.get(&this, "relay").await?, handle.clone()])
                    .with("output", output.clone())
                    .with("metadata", metadata.clone()),
            )
            .await?;
            return Ok(Flow::Return(Val::None));
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                let retry_exc = Val::from(error_10.clone());
                done_9 = block(async {
                    return Ok(Flow::Return(retry_exc.clone()));
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayRuntime._close_scope_handle`
fn relay_runtime_close_scope_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let handle = locals.take("handle");
        let output = locals.take("output");
        let allow_closing = locals.take("allow_closing");
        let failure_label = locals.take("failure_label");
        let drain_limit = locals.take("drain_limit");
        let operation_already_held = locals.take("operation_already_held");
        if handle.is_none() {
            return Ok(Val::None);
        }
        let run_in_session = if world.is_true(&operation_already_held).await? {
            world.get(&this, "_run_in_session_untracked").await?
        } else {
            world.get(&this, "run_in_session").await?
        };
        let mut failure = Val::None;
        let mut done_1 = block(async {
            failure = world
                .call(
                    &run_in_session,
                    "__call__",
                    Args::new([
                        session.clone(),
                        world.get(&this, "_pop_with_drain").await?,
                        handle.clone(),
                    ])
                    .with("output", {
                        let first_2 = output.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    })
                    .with(
                        "metadata",
                        call(
                            world,
                            "agent.relay_runtime:runtime_metadata",
                            Args::new([world.get(&this, "runtime_id").await?]),
                        )
                        .await?,
                    )
                    .with("session_root", world.get(&session, "handle").await?)
                    .with("drain_limit", drain_limit.clone())
                    .with("allow_closing", allow_closing.clone())
                    .with(
                        "timeout",
                        world
                            .look_up("agent.relay_runtime:SCOPE_OP_TIMEOUT")
                            .await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    failure = exc.clone();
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
        Ok(if failure.is_none() {
            Val::None
        } else {
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &failure_label, ' ', "").await?;
                shown_4.push_str(": ");
                shown_4 += &shown(world, &failure, ' ', "").await?;
                Val::from(shown_4)
            }
        })
    })
}

/// `agent.relay_runtime:RelayRuntime.close_session`
fn relay_runtime_close_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:RuntimeError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world.call(&this, "_operation", Args::default()).await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(&this, "_close_session", Args::new([event.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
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

/// `agent.relay_runtime:RelayRuntime._close_session`
fn relay_runtime_close_session_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let session_id = call(
            world,
            "agent.relay_runtime:_session_id",
            Args::new([event.clone()]),
        )
        .await?;
        let session = world
            .call(&this, "_lookup", Args::new([session_id.clone()]))
            .await?;
        if session.is_none() {
            world
                .call(&this, "_forget_subagent", Args::new([session_id.clone()]))
                .await?;
            return Ok(Val::None);
        }
        let mut failure = Val::None;
        let scope_1 = world.get(&session, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&world.get(&session, "closing").await?)
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            world.set(&session, "closing", Val::Bool(true)).await?;
            if !world.get(&session, "handle").await?.is_none() {
                failure = world
                    .call(
                        &this,
                        "_close_scope_handle",
                        Args::new([session.clone(), world.get(&session, "handle").await?])
                            .with("output", NewDict::default().done())
                            .with("allow_closing", Val::Bool(true))
                            .with("failure_label", text("session scope close failed"))
                            .with("operation_already_held", Val::Bool(true)),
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
        let scope_3 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            if is_same(
                &world
                    .call(
                        &world.get(&this, "_sessions").await?,
                        "get",
                        Args::new([session_id.clone()]),
                    )
                    .await?,
                &session,
            ) {
                remove_item(world, &world.get(&this, "_sessions").await?, &session_id).await?;
            }
            world
                .call(&this, "_forget_subagent", Args::new([session_id.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&failure).await? {
            world
                .call(
                    &world.look_up("agent.relay_runtime:logger").await?,
                    "warning",
                    Args::new([
                        text("Hermes Relay session %s closed with errors: %s"),
                        session_id.clone(),
                        failure.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayRuntime.shutdown`
fn relay_runtime_shutdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let mut has_active_operations = Val::None;
        let scope_1 = world.get(&this.get(), "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&world.get(&this.get(), "_shutdown_started").await?)
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            let value_3 = Val::Bool(true);
            let new_4 = value_3.clone();
            world.set(&this.get(), "_shutdown_started", new_4).await?;
            let new_5 = value_3.clone();
            world.set(&this.get(), "_closing", new_5).await?;
            has_active_operations = Val::Bool(
                ordered(
                    world,
                    &world.get(&this.get(), "_active_operations").await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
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
        if !world.is_true(&has_active_operations).await? {
            world
                .call(&this.get(), "_finish_shutdown", Args::default())
                .await?;
            return Ok(Val::None);
        }
        let thread = call(
            world,
            "threading:Thread",
            Args::default()
                .with(
                    "target",
                    world.closure(
                        "agent.relay_runtime:RelayRuntime.shutdown.<locals>.<lambda>",
                        &[],
                        relay_runtime_shutdown_lambda,
                        vec![],
                        &[("self", &this)],
                    ),
                )
                .with("name", {
                    let mut shown_6 = String::new();
                    shown_6.push_str("hermes-nemo-relay-shutdown-");
                    shown_6 += &shown(
                        world,
                        &item(
                            world,
                            &world.get(&this.get(), "runtime_id").await?,
                            &slice(world, Val::None, Val::Int(8), Val::None).await?,
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_6)
                })
                .with("daemon", Val::Bool(true)),
        )
        .await?;
        let mut done_7 = block(async {
            world.call(&thread, "start", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_7 = block(async {
                    let scope_9 = world.get(&this.get(), "_sessions_lock").await?;
                    enter(world, &scope_9).await?;
                    let done_10 = block(async {
                        let new_11 = Val::Bool(false);
                        world.set(&this.get(), "_shutdown_started", new_11).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_9, done_10).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    world
                        .call(
                            &world.look_up("agent.relay_runtime:logger").await?,
                            "warning",
                            Args::new([text("Hermes Relay deferred shutdown could not start")])
                                .with("exc_info", error_8.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayRuntime.shutdown.<locals>.<lambda>`
fn relay_runtime_shutdown_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        Ok(Val::tuple([
            world
                .call(
                    &world.get(&this.get(), "_operations_idle").await?,
                    "wait",
                    Args::default(),
                )
                .await?,
            world
                .call(&this.get(), "_finish_shutdown", Args::default())
                .await?,
        ]))
    })
}

/// `agent.relay_runtime:RelayRuntime._finish_shutdown`
fn relay_runtime_finish_shutdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            let mut session_ids = Val::None;
            let scope_2 = world.get(&this, "_sessions_lock").await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                session_ids = call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "_sessions").await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let mut each_4 = Each::of(world, &session_ids).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let session_id = thing_5;
                call(
                    world,
                    "agent.relay_runtime:_warn_on_error",
                    Args::new([
                        text("runtime operation"),
                        world.get(&this, "_close_session").await?,
                        {
                            let new_6 = NewDict::default();
                            new_6.put(text("session_id"), session_id.clone());
                            new_6.done()
                        },
                    ]),
                )
                .await?;
            }
            if world
                .is_true(&world.get(&this, "_plugin_configuration_registered").await?)
                .await?
            {
                if world
                    .is_true(
                        &world
                            .call(&this, "_plugins_active", Args::default())
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &this,
                            "release_managed_execution",
                            Args::new([world
                                .look_up("agent.relay_runtime:RELAY_PLUGINS_EXECUTION_CONSUMER")
                                .await?]),
                        )
                        .await?;
                }
                world
                    .call(
                        &world
                            .look_up("agent.relay_runtime:_PLUGIN_CONFIGURATION")
                            .await?,
                        "release",
                        Args::new([this.clone()]),
                    )
                    .await?;
                world
                    .set(&this, "_plugin_configuration_registered", Val::Bool(false))
                    .await?;
                let scope_7 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:Exception")?]),
                )
                .await?;
                enter(world, &scope_7).await?;
                let done_8 = block(async {
                    call(
                        world,
                        "atexit:unregister",
                        Args::new([world.get(&this, "shutdown").await?]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_7, done_8).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    let scope_10 = world.get(&this, "_sessions_lock").await?;
                    enter(world, &scope_10).await?;
                    let done_11 = block(async {
                        world
                            .set(&this, "_shutdown_started", Val::Bool(false))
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
                        .call(
                            &world.look_up("agent.relay_runtime:logger").await?,
                            "warning",
                            Args::new([text("Hermes Relay shutdown failed")])
                                .with("exc_info", error_9.clone()),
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
        let scope_12 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_12).await?;
        let done_13 = block(async {
            world
                .call(
                    &world.get(&this, "_shutdown_complete").await?,
                    "set",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_12, done_13).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:NoopRelayRuntime.apply_tool_request_intercepts`
fn noop_relay_runtime_apply_tool_request_intercepts(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let args_ = locals.take("args");
        Ok(args_.clone())
    })
}

/// `agent.relay_runtime:NoopRelayRuntime.retain_managed_execution`
fn noop_relay_runtime_retain_managed_execution(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `agent.relay_runtime:NoopRelayRuntime.<lambda>:873`
fn noop_relay_runtime_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `agent.relay_runtime:NoopRelayRuntime.<lambda>:874`
fn noop_relay_runtime_lambda_2(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `agent.relay_runtime:RelayHostRegistry.__init__`
fn relay_host_registry_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_hosts", NewDict::default().done())
            .await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayHostRegistry.for_profile`
fn relay_host_registry_for_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile_key = locals.take("profile_key");
        let create = locals.take("create");
        let key = {
            let first_1 = profile_key.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "agent.relay_runtime:current_profile_key",
                    Args::default(),
                )
                .await?
            }
        };
        let scope_2 = world.get(&this, "_lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let mut host = world
                .call(
                    &world.get(&this, "_hosts").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !host.is_none() || !world.is_true(&create).await? {
                return Ok(Flow::Return(host.clone()));
            }
            let mut done_4 = block(async {
                host = call(
                    world,
                    "agent.relay_runtime:RelayRuntime",
                    Args::default().with("profile_key", key.clone()),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_5.clone());
                    done_4 = block(async {
                        world
                            .call(
                                &world.look_up("agent.relay_runtime:logger").await?,
                                "warning",
                                Args::new([text("Hermes Relay runtime initialization failed")])
                                    .with("exc_info", error_5.clone()),
                            )
                            .await?;
                        host = call(
                            world,
                            "agent.relay_runtime:NoopRelayRuntime",
                            Args::default().with("profile_key", key.clone()).with(
                                "reason",
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let new_6 = host.clone();
            put_item(world, &world.get(&this, "_hosts").await?, &key, new_6).await?;
            return Ok(Flow::Return(host.clone()));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelayHostRegistry.shutdown_all`
fn relay_host_registry_shutdown_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut hosts = Val::None;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:list",
                        Args::new([world
                            .call(
                                &world.get(&this, "_hosts").await?,
                                "values",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                    NewDict::default().done(),
                ]),
            )
            .await?;
            hosts = part_3;
            world.set(&this, "_hosts", part_4).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_5 = Each::of(world, &hosts).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let host = thing_6;
            world.call(&host, "shutdown", Args::default()).await?;
        }
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &hosts).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let host_2 = thing_9;
                    if !(world
                        .is_instance(
                            &host_2,
                            &world.look_up("agent.relay_runtime:RelayRuntime").await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_7.push(world.get(&host_2, "_shutdown_complete").await?);
                }
                all_7
            })]),
        )
        .await
    })
}

/// `agent.relay_runtime:ConversationLease.live_runtime`
fn conversation_lease_live_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if world
                .is_instance(
                    &world.get(&this, "host").await?,
                    &world.look_up("agent.relay_runtime:RelayRuntime").await?,
                )
                .await?
                && (!world.get(&this, "session").await?.is_none())
            {
                world.get(&this, "host").await?
            } else {
                Val::None
            },
        )
    })
}

/// `agent.relay_runtime:_warn_on_error`
fn warn_on_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let what = locals.take("what");
        let callback = locals.take("callback");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &callback,
                        "__call__",
                        Args::default()
                            .all(&args_, world)
                            .await?
                            .all_named(&kwargs, world)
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
                    world
                        .call(
                            &world.look_up("agent.relay_runtime:logger").await?,
                            "warning",
                            Args::new([text("Hermes Relay %s failed"), what.clone()])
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
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:_flag_open_session`
fn flag_open_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let flag = locals.take("flag");
        let scope_1 = world.get(&session, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !(world
                .is_true(&world.get(&session, "closing").await?)
                .await?)
            {
                call(
                    world,
                    "builtins:setattr",
                    Args::new([session.clone(), flag.clone(), Val::Bool(true)]),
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

/// `agent.relay_runtime:RelaySessionCoordinator.__init__`
fn relay_session_coordinator_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let registry = locals.take("registry");
        world.set(&this, "registry", registry.clone()).await?;
        world
            .set(
                &this,
                "_initializer_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_session_initializers", NewDict::default().done())
            .await?;
        world
            .set(
                &this,
                "_active_turns_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_active_turns", NewDict::default().done())
            .await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator.register_session_initializer`
fn relay_session_coordinator_register_session_initializer(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let callback = locals.take("callback");
        let scope_1 = world.get(&this, "_initializer_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let new_3 = callback.clone();
            put_item(
                world,
                &world.get(&this, "_session_initializers").await?,
                &name,
                new_3,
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

/// `agent.relay_runtime:RelaySessionCoordinator._prepare_session`
fn relay_session_coordinator_prepare_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let context = locals.take("context");
        let mut initializers = Val::None;
        let scope_1 = world.get(&this, "_initializer_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            initializers = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.get(&this, "_session_initializers").await?,
                        "items",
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
        let mut each_3 = Each::of(world, &initializers).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let name = part_5;
            let callback = part_6;
            let mut done_7 = block(async {
                world
                    .call(
                        &callback,
                        "__call__",
                        Args::new([host.clone(), context.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    done_7 = block(async {
                        world
                            .call(
                                &world.look_up("agent.relay_runtime:logger").await?,
                                "warning",
                                Args::new([
                                    text("Hermes Relay session initializer failed: %s"),
                                    name.clone(),
                                ])
                                .with("exc_info", error_8.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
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
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator.acquire_conversation`
fn relay_session_coordinator_acquire_conversation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile_key = locals.take("profile_key");
        let session_id = locals.take("session_id");
        let platform = locals.take("platform");
        let parent_session_id = locals.take("parent_session_id");
        let model = locals.take("model");
        let session_cwd = locals.take("session_cwd");
        let turn_cwd = locals.take("turn_cwd");
        let host = {
            let first_1 = world
                .call(
                    &world.get(&this, "registry").await?,
                    "for_profile",
                    Args::new([profile_key.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "agent.relay_runtime:NoopRelayRuntime",
                    Args::new([
                        profile_key.clone(),
                        text("Relay host creation was disabled"),
                    ]),
                )
                .await?
            }
        };
        let mut session = Val::None;
        if world
            .is_instance(
                &host,
                &world.look_up("agent.relay_runtime:RelayRuntime").await?,
            )
            .await?
        {
            let context = {
                let new_2 = NewDict::default();
                new_2.put(text("profile_key"), profile_key.clone());
                new_2.put(text("session_id"), session_id.clone());
                new_2.put(text("platform"), platform.clone());
                new_2.put(text("parent_session_id"), parent_session_id.clone());
                new_2.put(text("model"), model.clone());
                new_2.put(text("cwd"), session_cwd.clone());
                new_2.done()
            };
            session = call(
                world,
                "agent.relay_runtime:_warn_on_error",
                Args::new([
                    text("conversation initialization"),
                    world.get(&this, "_open_conversation_session").await?,
                    host.clone(),
                    context.clone(),
                ]),
            )
            .await?;
        }
        let mut effective_turn_cwd = Val::None;
        if !turn_cwd.is_none() {
            effective_turn_cwd = world
                .call(
                    &call(
                        world,
                        "agent.relay_runtime:_scope_input",
                        Args::new([turn_cwd.clone()]),
                    )
                    .await?,
                    "get",
                    Args::new([text("cwd"), text("")]),
                )
                .await?;
        } else if !session_cwd.is_none() {
            effective_turn_cwd = world
                .call(
                    &call(
                        world,
                        "agent.relay_runtime:_scope_input",
                        Args::new([session_cwd.clone()]),
                    )
                    .await?,
                    "get",
                    Args::new([text("cwd"), text("")]),
                )
                .await?;
        } else if !session.is_none() {
            let scope_3 = world.get(&session, "lock").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                effective_turn_cwd = world.get(&session, "cwd").await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        } else {
            effective_turn_cwd = text("");
        }
        call(
            world,
            "agent.relay_runtime:ConversationLease",
            Args::default()
                .with("profile_key", profile_key.clone())
                .with("session_id", session_id.clone())
                .with("platform", platform.clone())
                .with("host", host.clone())
                .with("session", session.clone())
                .with("parent_session_id", parent_session_id.clone())
                .with("turn_cwd", effective_turn_cwd.clone()),
        )
        .await
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator._open_conversation_session`
fn relay_session_coordinator_open_conversation_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let context = locals.take("context");
        world
            .call(
                &this,
                "_prepare_session",
                Args::new([host.clone(), context.clone()]),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &context, &text("session_id")).await?,
                item(world, &context, &text("parent_session_id")).await?,
            ]),
        )
        .await?;
        let session_id = part_1;
        let parent_session_id = part_2;
        let metadata = {
            let new_3 = NewDict::default();
            new_3.put(text("hermes.execution_surface"), {
                let first_4 = item(world, &context, &text("platform")).await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("unknown")
                }
            });
            new_3.done()
        };
        let cwd = world
            .call(&context, "get", Args::new([text("cwd")]))
            .await?;
        if world.is_true(&parent_session_id).await?
            && (!equal(world, &parent_session_id, &session_id).await?)
        {
            let event = {
                let new_5 = NewDict::default();
                new_5.put(text("parent_session_id"), parent_session_id.clone());
                new_5.put(text("child_session_id"), session_id.clone());
                new_5.done()
            };
            return world
                .call(
                    &host,
                    "register_subagent",
                    Args::new([event.clone()])
                        .with("metadata", metadata.clone())
                        .with("cwd", cwd.clone()),
                )
                .await;
        }
        world
            .call(
                &host,
                "ensure_session",
                Args::new([{
                    let new_6 = NewDict::default();
                    new_6.put(text("session_id"), session_id.clone());
                    new_6.done()
                }])
                .with("metadata", metadata.clone())
                .with("cwd", cwd.clone()),
            )
            .await
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator.begin_turn`
fn relay_session_coordinator_begin_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lease = locals.take("lease");
        let turn_id = locals.take("turn_id");
        let task_id = locals.take("task_id");
        let metadata = locals.take("metadata");
        if world.is_true(&world.get(&lease, "released").await?).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Hermes Relay conversation lease is released")]),
                )
                .await?,
            )
            .await);
        }
        let turn = call(
            world,
            "agent.relay_runtime:RelayTurnContext",
            Args::default()
                .with("lease", lease.clone())
                .with("turn_id", turn_id.clone())
                .with("task_id", task_id.clone()),
        )
        .await?;
        let key = Val::tuple([
            world.get(&lease, "profile_key").await?,
            world.get(&lease, "session_id").await?,
        ]);
        let scope_1 = world.get(&this, "_active_turns_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if world.is_true(&world.call(&world.get(&this, "_active_turns").await?, "get", Args::new([key.clone()])).await?).await? {
world.set(&turn, "relay_enabled", Val::Bool(false)).await?;
world.call(&world.look_up("agent.relay_runtime:logger").await?, "warning", Args::new([text("Skipping Relay instrumentation for concurrent Hermes turn %s in session %s"), turn_id.clone(), world.get(&lease, "session_id").await?])).await?;
}
else {
let new_3 = set(world, vec![call(world, "builtins:id", Args::new([turn.clone()])).await?]).await?;
put_item(world, &world.get(&this, "_active_turns").await?, &key, new_3).await?;
world.set(&turn, "_active_registered", Val::Bool(true)).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let host = if world
            .is_true(&world.get(&turn, "relay_enabled").await?)
            .await?
        {
            world.call(&lease, "live_runtime", Args::default()).await?
        } else {
            Val::None
        };
        if !host.is_none() {
            call(
                world,
                "agent.relay_runtime:_warn_on_error",
                Args::new([
                    text("segment rotation"),
                    world.get(&this, "_maybe_rotate_segment").await?,
                    host.clone(),
                    world.get(&lease, "session").await?,
                ]),
            )
            .await?;
            let turn_metadata = call(
                world,
                "builtins:dict",
                Args::new([{
                    let first_4 = metadata.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        NewDict::default().done()
                    }
                }]),
            )
            .await?;
            world
                .call(
                    &turn_metadata,
                    "update",
                    Args::new([call(
                        world,
                        "agent.relay_runtime:runtime_metadata",
                        Args::new([world.get(&host, "runtime_id").await?])
                            .all_named(
                                &{
                                    let new_5 = NewDict::default();
                                    new_5.put(text("hermes.execution_surface"), {
                                        let first_6 = world.get(&lease, "platform").await?;
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            text("unknown")
                                        }
                                    });
                                    new_5.done()
                                },
                                world,
                            )
                            .await?,
                    )
                    .await?]),
                )
                .await?;
            world
                .set(
                    &turn,
                    "handle",
                    call(
                        world,
                        "agent.relay_runtime:_warn_on_error",
                        Args::new([
                            text("turn initialization"),
                            world.get(&host, "run_in_session").await?,
                            world.get(&lease, "session").await?,
                            world.get(&host, "relay.scope.push").await?,
                            world.look_up("agent.relay_runtime:TURN_SCOPE").await?,
                            world.get(&host, "relay.ScopeType.Function").await?,
                        ])
                        .with("handle", world.get(&lease, "session.handle").await?)
                        .with(
                            "input",
                            call(
                                world,
                                "agent.relay_runtime:_scope_input",
                                Args::new([world.get(&lease, "turn_cwd").await?]),
                            )
                            .await?,
                        )
                        .with("metadata", turn_metadata.clone())
                        .with(
                            "timeout",
                            world
                                .look_up("agent.relay_runtime:SCOPE_OP_TIMEOUT")
                                .await?,
                        ),
                    )
                    .await?,
                )
                .await?;
        }
        world
            .set(
                &turn,
                "_previous_turn",
                world
                    .call(
                        &world.look_up("agent.relay_runtime:_CURRENT_TURN").await?,
                        "get",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
        world
            .call(
                &world.look_up("agent.relay_runtime:_CURRENT_TURN").await?,
                "set",
                Args::new([turn.clone()]),
            )
            .await?;
        Ok(turn.clone())
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator._maybe_rotate_segment`
fn relay_session_coordinator_maybe_rotate_segment(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host = locals.take("host");
        let session = locals.take("session");
        let config = call(
            world,
            "agent.relay_runtime:_segments_config",
            Args::default(),
        )
        .await?;
        let cap = item(world, &config, &text("max_turns")).await?;
        let compaction = {
            let first_1 = item(world, &config, &text("on_compaction")).await?;
            if world.is_true(&first_1).await? {
                world.get(&session, "rotate_pending").await?
            } else {
                first_1
            }
        };
        if world.is_true(&compaction).await?
            || ((ordered(world, &cap, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && (ordered(
                    world,
                    &world.get(&session, "segment_turns").await?,
                    &cap,
                    std::cmp::Ordering::is_ge,
                )
                .await?))
        {
            world
                .call(
                    &host,
                    "rotate_session_scope",
                    Args::new([session.clone()]).with(
                        "reason",
                        if world.is_true(&compaction).await? {
                            text("compaction")
                        } else {
                            text("max_turns")
                        },
                    ),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator.end_turn`
fn relay_session_coordinator_end_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let turn = locals.take("turn");
        let outcome = locals.take("outcome");
        let scope_1 = world.get(&turn, "finalize_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&turn, "closed").await?).await? {
                world
                    .call(&this, "_reset_turn_context", Args::new([turn.clone()]))
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            world.set(&turn, "closed", Val::Bool(true)).await?;
            let lease = world.get(&turn, "lease").await?;
            let host = world.call(&lease, "live_runtime", Args::default()).await?;
            let done_3 = block(async {
                if !host.is_none() {
                    world
                        .call(
                            &this,
                            "_close_turn_scope",
                            Args::new([host.clone(), turn.clone()])
                                .with("outcome", outcome.clone()),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            let end_4 = block(async {
                if world
                    .is_true(&world.get(&turn, "_active_registered").await?)
                    .await?
                    && !host.is_none()
                {
                    let scope_5 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_5).await?;
                    let done_6 = block(async {
                        let scope_7 = world.get(&lease, "session.lock").await?;
                        enter(world, &scope_7).await?;
                        let done_8 = block(async {
                            let own_9 = world.get(&lease, "session").await?;
                            let new = change(
                                world,
                                Op::Add,
                                &world.get(&own_9, "segment_turns").await?,
                                &Val::Int(1),
                            )
                            .await?;
                            world.set(&own_9, "segment_turns", new).await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        match leave(world, &scope_7, done_8).await? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_5, done_6).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                let done_10 = block(async {
                    if world
                        .is_true(&world.get(&lease, "parent_session_id").await?)
                        .await?
                        && world
                            .is_instance(
                                &world.get(&lease, "host").await?,
                                &world.look_up("agent.relay_runtime:RelayRuntime").await?,
                            )
                            .await?
                    {
                        call(
                            world,
                            "agent.relay_runtime:_warn_on_error",
                            Args::new([
                                text("child conversation finalization"),
                                world.get(&lease, "host.unregister_subagent").await?,
                                {
                                    let new_11 = NewDict::default();
                                    new_11.put(
                                        text("child_session_id"),
                                        world.get(&lease, "session_id").await?,
                                    );
                                    new_11.done()
                                },
                            ]),
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                let end_12 = block(async {
                    world
                        .call(&this, "_unregister_active_turn", Args::new([turn.clone()]))
                        .await?;
                    world
                        .call(&this, "_reset_turn_context", Args::new([turn.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await?;
                match end_12 {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                match done_10? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                world
                    .call(&this, "_consume_deferred_close", Args::new([lease.clone()]))
                    .await?;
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
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator._close_turn_scope`
fn relay_session_coordinator_close_turn_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let turn = locals.take("turn");
        let outcome = locals.take("outcome");
        world
            .call(
                &this,
                "_finish_logical_calls",
                Args::new([turn.clone()]).with("outcome", outcome.clone()),
            )
            .await?;
        let failure = world
            .call(
                &host,
                "_close_scope_handle",
                Args::new([
                    world.get(&turn, "lease.session").await?,
                    world.get(&turn, "handle").await?,
                ])
                .with("output", {
                    let new_1 = NewDict::default();
                    new_1.put(text("outcome"), outcome.clone());
                    new_1.done()
                })
                .with("failure_label", text("turn scope close failed")),
            )
            .await?;
        if world.is_true(&failure).await? {
            world
                .call(
                    &world.look_up("agent.relay_runtime:logger").await?,
                    "warning",
                    Args::new([
                        text("Hermes Relay turn finalization failed: %s"),
                        failure.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator._consume_deferred_close`
fn relay_session_coordinator_consume_deferred_close(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lease = locals.take("lease");
        let host = world.call(&lease, "live_runtime", Args::default()).await?;
        if host.is_none() {
            return Ok(Val::None);
        }
        let mut pending = Val::None;
        let scope_1 = world.get(&lease, "session.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            pending = {
                let first_3 = world.get(&lease, "session.close_pending").await?;
                if world.is_true(&first_3).await? {
                    Val::Bool(
                        !(world
                            .is_true(&world.get(&lease, "session.closing").await?)
                            .await?),
                    )
                } else {
                    first_3
                }
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&pending).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "has_active_turn",
                            Args::default()
                                .with("profile_key", world.get(&lease, "profile_key").await?)
                                .with("session_id", world.get(&lease, "session_id").await?),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &host,
                    "close_session",
                    Args::new([{
                        let new_4 = NewDict::default();
                        new_4.put(text("session_id"), world.get(&lease, "session_id").await?);
                        new_4.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator.notify_session_compacted`
fn relay_session_coordinator_notify_session_compacted(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile_key = locals.take("profile_key");
        let session_id = locals.take("session_id");
        let old_session_id = locals.take("old_session_id");
        if !(world
            .is_true(
                &item(
                    world,
                    &call(
                        world,
                        "agent.relay_runtime:_segments_config",
                        Args::default(),
                    )
                    .await?,
                    &text("on_compaction"),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let host = world
            .call(
                &world.get(&this, "registry").await?,
                "for_profile",
                Args::new([profile_key.clone()]),
            )
            .await?;
        if !(world
            .is_instance(
                &host,
                &world.look_up("agent.relay_runtime:RelayRuntime").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if world.is_true(&old_session_id).await?
            && (!equal(world, &old_session_id, &session_id).await?)
        {
            let old_session = world
                .call(&host, "_lookup", Args::new([old_session_id.clone()]))
                .await?;
            if !old_session.is_none()
                && world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "has_active_turn",
                                Args::default()
                                    .with("profile_key", profile_key.clone())
                                    .with("session_id", old_session_id.clone()),
                            )
                            .await?,
                    )
                    .await?
            {
                call(
                    world,
                    "agent.relay_runtime:_flag_open_session",
                    Args::new([old_session.clone(), text("close_pending")]),
                )
                .await?;
            } else {
                world
                    .call(
                        &host,
                        "close_session",
                        Args::new([{
                            let new_1 = NewDict::default();
                            new_1.put(text("session_id"), old_session_id.clone());
                            new_1.done()
                        }]),
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        let session = world
            .call(&host, "_lookup", Args::new([session_id.clone()]))
            .await?;
        if !session.is_none() {
            call(
                world,
                "agent.relay_runtime:_flag_open_session",
                Args::new([session.clone(), text("rotate_pending")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator.has_active_turn`
fn relay_session_coordinator_has_active_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile_key = locals.take("profile_key");
        let session_id = locals.take("session_id");
        let scope_1 = world.get(&this, "_active_turns_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world.get(&this, "_active_turns").await?,
                            "get",
                            Args::new([Val::tuple([profile_key.clone(), session_id.clone()])]),
                        )
                        .await?]),
                )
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

/// `agent.relay_runtime:RelaySessionCoordinator._unregister_active_turn`
fn relay_session_coordinator_unregister_active_turn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let turn = locals.take("turn");
        if !(world
            .is_true(&world.get(&turn, "_active_registered").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let key = Val::tuple([
            world.get(&turn, "lease.profile_key").await?,
            world.get(&turn, "lease.session_id").await?,
        ]);
        let scope_1 = world.get(&this, "_active_turns_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let active = world
                .call(
                    &world.get(&this, "_active_turns").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !active.is_none() {
                world
                    .call(
                        &active,
                        "discard",
                        Args::new([call(world, "builtins:id", Args::new([turn.clone()])).await?]),
                    )
                    .await?;
                if !world.is_true(&active).await? {
                    remove_item(world, &world.get(&this, "_active_turns").await?, &key).await?;
                }
            }
            world
                .set(&turn, "_active_registered", Val::Bool(false))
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

/// `agent.relay_runtime:RelaySessionCoordinator.finish_logical_calls`
fn relay_session_coordinator_finish_logical_calls(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let turn = locals.take("turn");
        let outcome = locals.take("outcome");
        let scope_1 = world.get(&turn, "finalize_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !(world.is_true(&world.get(&turn, "closed").await?).await?) {
                world
                    .call(
                        &this,
                        "_finish_logical_calls",
                        Args::new([turn.clone()]).with("outcome", outcome.clone()),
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

/// `agent.relay_runtime:RelaySessionCoordinator._finish_logical_calls`
fn relay_session_coordinator_finish_logical_calls_2(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let turn = locals.take("turn");
        let outcome = locals.take("outcome");
        let lease = world.get(&turn, "lease").await?;
        let host = world.call(&lease, "live_runtime", Args::default()).await?;
        if host.is_none() {
            return Ok(Val::None);
        }
        let mut logical_calls = Val::None;
        let scope_1 = world.get(&turn, "logical_llm_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            logical_calls = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.get(&turn, "logical_llm_calls").await?,
                        "items",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            world
                .call(
                    &world.get(&turn, "logical_llm_calls").await?,
                    "clear",
                    Args::default(),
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
        let mut pending_request_id = Val::None;
        let mut pending_handle = Val::None;
        while world.is_true(&logical_calls).await? {
            let [part_3, part_4] =
                unpack(world, &item(world, &logical_calls, &Val::Int(-1)).await?).await?;
            let _request_id = part_3;
            let logical_handle = part_4;
            let failure = world
                .call(
                    &host,
                    "_close_scope_handle",
                    Args::new([world.get(&lease, "session").await?, logical_handle.clone()])
                        .with("output", {
                            let new_5 = NewDict::default();
                            new_5.put(text("outcome"), outcome.clone());
                            new_5.done()
                        })
                        .with("failure_label", text("logical LLM scope close failed")),
                )
                .await?;
            if failure.is_none() {
                world.call(&logical_calls, "pop", Args::default()).await?;
                continue;
            }
            let scope_6 = world.get(&turn, "logical_llm_lock").await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                let mut each_8 = Each::of(world, &logical_calls).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let [part_10, part_11] = unpack(world, &thing_9).await?;
                    pending_request_id = part_10;
                    pending_handle = part_11;
                    world
                        .call(
                            &world.get(&turn, "logical_llm_calls").await?,
                            "setdefault",
                            Args::new([pending_request_id.clone(), pending_handle.clone()]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world
                .call(
                    &world.look_up("agent.relay_runtime:logger").await?,
                    "warning",
                    Args::new([
                        text("Hermes Relay logical LLM finalization failed: %s"),
                        failure.clone(),
                    ]),
                )
                .await?;
            break;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator._reset_turn_context`
fn relay_session_coordinator_reset_turn_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let turn = locals.take("turn");
        if !is_same(
            &world
                .call(
                    &world.look_up("agent.relay_runtime:_CURRENT_TURN").await?,
                    "get",
                    Args::default(),
                )
                .await?,
            &turn,
        ) {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&turn, "_previous_turn").await?,
                set(
                    world,
                    vec![call(world, "builtins:id", Args::new([turn.clone()])).await?],
                )
                .await?,
            ]),
        )
        .await?;
        let mut previous = part_1;
        let seen = part_2;
        while !previous.is_none()
            && world
                .is_true(&world.get(&previous, "closed").await?)
                .await?
            && (!contains(
                world,
                &seen,
                &call(world, "builtins:id", Args::new([previous.clone()])).await?,
            )
            .await?)
        {
            world
                .call(
                    &seen,
                    "add",
                    Args::new([call(world, "builtins:id", Args::new([previous.clone()])).await?]),
                )
                .await?;
            previous = world.get(&previous, "_previous_turn").await?;
        }
        if !previous.is_none()
            && world
                .is_true(&world.get(&previous, "closed").await?)
                .await?
        {
            previous = Val::None;
        }
        world
            .call(
                &world.look_up("agent.relay_runtime:_CURRENT_TURN").await?,
                "set",
                Args::new([previous.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator.release_conversation`
fn relay_session_coordinator_release_conversation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease = locals.take("lease");
        world.set(&lease, "released", Val::Bool(true)).await?;
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:RelaySessionCoordinator.finalize_conversation`
fn relay_session_coordinator_finalize_conversation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile_key = locals.take("profile_key");
        let session_id = locals.take("session_id");
        let host = world
            .call(
                &world.get(&this, "registry").await?,
                "for_profile",
                Args::new([profile_key.clone()]).with("create", Val::Bool(false)),
            )
            .await?;
        if world
            .is_instance(
                &host,
                &world.look_up("agent.relay_runtime:RelayRuntime").await?,
            )
            .await?
        {
            world
                .call(
                    &host,
                    "close_session",
                    Args::new([{
                        let new_1 = NewDict::default();
                        new_1.put(text("session_id"), session_id.clone());
                        new_1.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:current_turn`
fn current_turn(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world.look_up("agent.relay_runtime:_CURRENT_TURN").await?,
                "get",
                Args::default(),
            )
            .await
    })
}

/// `agent.relay_runtime:active_turn`
fn active_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let turn = call(world, "agent.relay_runtime:current_turn", Args::default()).await?;
        if turn.is_none()
            || !(world
                .is_true(&world.get(&turn, "relay_enabled").await?)
                .await?)
            || world.is_true(&world.get(&turn, "closed").await?).await?
            || world
                .is_true(&world.get(&turn, "lease.released").await?)
                .await?
        {
            return Ok(Val::None);
        }
        let lease = world.get(&turn, "lease").await?;
        if (!equal(
            world,
            &world.get(&lease, "profile_key").await?,
            &call(
                world,
                "agent.relay_runtime:current_profile_key",
                Args::default(),
            )
            .await?,
        )
        .await?)
            || (!session_id.is_none()
                && (!equal(world, &world.get(&lease, "session_id").await?, &session_id).await?))
        {
            return Ok(Val::None);
        }
        if world
            .is_instance(
                &world.get(&lease, "host").await?,
                &world.look_up("agent.relay_runtime:RelayRuntime").await?,
            )
            .await?
            && ((world.get(&lease, "session").await?.is_none())
                || (!is_same(
                    &world
                        .call(
                            &world.get(&lease, "host").await?,
                            "get_session",
                            Args::new([world.get(&lease, "session_id").await?]),
                        )
                        .await?,
                    &world.get(&lease, "session").await?,
                )))
        {
            return Ok(Val::None);
        }
        Ok(turn.clone())
    })
}

/// `agent.relay_runtime:current_profile_key`
fn current_profile_key(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = world
            .call(
                &call(
                    world,
                    "agent.relay_runtime:get_hermes_home",
                    Args::default(),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(&world.call(&home, "is_absolute", Args::default()).await?)
            .await?)
        {
            return call(
                world,
                "builtins:str",
                Args::new([world.call(&home, "resolve", Args::default()).await?]),
            )
            .await;
        }
        Ok({
            let first_1 = world
                .call(
                    &world
                        .look_up("agent.relay_runtime:_PROFILE_KEY_CACHE")
                        .await?,
                    "get",
                    Args::new([call(world, "builtins:str", Args::new([home.clone()])).await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world
                            .look_up("agent.relay_runtime:_PROFILE_KEY_CACHE")
                            .await?,
                        "setdefault",
                        Args::new([
                            call(world, "builtins:str", Args::new([home.clone()])).await?,
                            call(
                                world,
                                "builtins:str",
                                Args::new([world.call(&home, "resolve", Args::default()).await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?
            }
        })
    })
}

/// `agent.relay_runtime:_load_nemo_relay`
fn load_nemo_relay(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "importlib:import_module",
            Args::new([text("nemo_relay")]),
        )
        .await
    })
}

/// `agent.relay_runtime:_configured_plugin_inputs`
fn configured_plugin_inputs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = call(
            world,
            "agent.relay_runtime:_explicit_plugins_toml",
            Args::default(),
        )
        .await?;
        let mut legacy_vars = Val::None;
        if config_path.is_none()
            && world
                .is_true(&{
                    legacy_vars = call(
                        world,
                        "agent.relay_runtime:configured_legacy_relay_env_vars",
                        Args::new([world.look_up("os:environ").await?]),
                    )
                    .await?;
                    legacy_vars.clone()
                })
                .await?
        {
            world.call(&world.look_up("agent.relay_runtime:logger").await?, "warning", Args::new([text("Legacy NeMo Relay exporter variables are set but no %s was provided. %s no longer configure Relay exporters; any standard user or system plugins.toml still applies. Run `hermes migrate relay` (or `hermes update`, which runs it for every profile) to generate %s and select it in .env."), world.look_up("agent.relay_runtime:RELAY_PLUGINS_CONFIG_ENV").await?, world.call(&text(", "), "join", Args::new([legacy_vars.clone()])).await?, op(world, Op::Div, &call(world, "agent.relay_runtime:get_hermes_home", Args::default()).await?, &text("relay-plugins.toml")).await?])).await?;
        }
        Ok(config_path.clone())
    })
}

/// `agent.relay_runtime:_explicit_plugins_toml`
fn explicit_plugins_toml(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configured = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([
                        world
                            .look_up("agent.relay_runtime:RELAY_PLUGINS_CONFIG_ENV")
                            .await?,
                        text(""),
                    ]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&configured).await? {
            return Ok(Val::None);
        }
        let config_path = world
            .call(
                &call(
                    world,
                    "agent.relay_runtime:Path",
                    Args::new([configured.clone()]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        let mut done_1 = block(async {
let mut config = Val::None;
let scope_2 = world.call(&config_path, "open", Args::new([text("rb")])).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let config_file = entered_4;
config = call(world, "tomllib:load", Args::new([config_file.clone()])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if contains(world, &config, &text("dynamic_plugins")).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("Hermes [[dynamic_plugins]] records are unsupported; use Relay [[plugins.dynamic]] records")])).await?).await);
}
return Ok(Flow::Return(config_path.clone()));
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "agent.relay_runtime:_RelayPluginConfigurationLoadError",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str(
                                    "Hermes Relay plugin configuration could not be loaded from ",
                                );
                                shown_6 += &shown(world, &config_path, ' ', "").await?;
                                shown_6.push_str("; continuing without Relay plugins");
                                Val::from(shown_6)
                            }]),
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
        Ok(Val::None)
    })
}

/// `agent.relay_runtime:_is_relay_host_conflict`
fn is_relay_host_conflict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&exc, &world.name("builtins:RuntimeError")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &world
                            .look_up("agent.relay_runtime:_RELAY_HOST_CONFLICT_MESSAGES")
                            .await?,
                        &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `agent.relay_runtime:_resolve_plugin_awaitable`
fn resolve_plugin_awaitable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.shared("value");
        if !(world
            .is_true(&call(world, "inspect:isawaitable", Args::new([value.get()])).await?)
            .await?)
        {
            return Ok(value.get());
        }
        let mut done_1 = block(async {
            call(world, "asyncio:get_running_loop", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "asyncio:run", Args::new([value.get()])).await?,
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
        call(
            world,
            "agent.relay_runtime:_run_on_daemon_thread",
            Args::new([world.closure(
                "agent.relay_runtime:_resolve_plugin_awaitable.<locals>.<lambda>",
                &[],
                resolve_plugin_awaitable_lambda,
                vec![],
                &[("value", &value)],
            )])
            .with("name", text("hermes-nemo-relay-plugin-lifecycle")),
        )
        .await
    })
}

/// `agent.relay_runtime:_resolve_plugin_awaitable.<locals>.<lambda>`
fn resolve_plugin_awaitable_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.shared("value");
        Ok(call(world, "asyncio:run", Args::new([value.get()])).await?)
    })
}

/// `agent.relay_runtime:_session_id`
fn session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&event, "get", Args::new([text("session_id")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.relay_runtime:_Lazy.__init__", lazy_init),
    code!("agent.relay_runtime:_Lazy.get", lazy_get),
    code!("agent.relay_runtime:_Lazy.reset", lazy_reset),
    code!(
        "agent.relay_runtime:_new_scope_op_executor",
        new_scope_op_executor
    ),
    code!("agent.relay_runtime:runtime_metadata", runtime_metadata),
    code!("agent.relay_runtime:_scope_input", scope_input),
    code!(
        "agent.relay_runtime:_run_on_daemon_thread",
        run_on_daemon_thread
    ),
    code!("agent.relay_runtime:pop_relay_scope", pop_relay_scope),
    code!("agent.relay_runtime:_current_top", current_top),
    code!("agent.relay_runtime:_same_handle", same_handle),
    code!(
        "agent.relay_runtime:_activation_requires_managed_execution",
        activation_requires_managed_execution
    ),
    code!(
        "agent.relay_runtime:_activation_config_paths",
        activation_config_paths
    ),
    code!(
        "agent.relay_runtime:_report_requires_managed_execution",
        report_requires_managed_execution
    ),
    code!(
        "agent.relay_runtime:_load_segments_config",
        load_segments_config
    ),
    code!(
        "agent.relay_runtime:RelayOperationLease.__init__",
        relay_operation_lease_init
    ),
    code!(
        "agent.relay_runtime:RelayOperationLease.run_in_session",
        relay_operation_lease_run_in_session
    ),
    code!(
        "agent.relay_runtime:RelayOperationLease.release",
        relay_operation_lease_release
    ),
    code!(
        "agent.relay_runtime:_ProcessRelayPluginConfiguration.__init__",
        process_relay_plugin_configuration_init
    ),
    code!(
        "agent.relay_runtime:_ProcessRelayPluginConfiguration.acquire",
        process_relay_plugin_configuration_acquire
    ),
    code!(
        "agent.relay_runtime:_ProcessRelayPluginConfiguration._activate",
        process_relay_plugin_configuration_activate
    ),
    code!(
        "agent.relay_runtime:_ProcessRelayPluginConfiguration._preflight",
        process_relay_plugin_configuration_preflight
    ),
    code!(
        "agent.relay_runtime:_ProcessRelayPluginConfiguration._initialize",
        process_relay_plugin_configuration_initialize
    ),
    code!(
        "agent.relay_runtime:_ProcessRelayPluginConfiguration.release",
        process_relay_plugin_configuration_release
    ),
    code!(
        "agent.relay_runtime:_ProcessRelayPluginConfiguration.reset_for_tests",
        process_relay_plugin_configuration_reset_for_tests
    ),
    code!(
        "agent.relay_runtime:_ProcessRelayPluginConfiguration.retry_pending_cleanup",
        process_relay_plugin_configuration_retry_pending_cleanup
    ),
    code!(
        "agent.relay_runtime:_ProcessRelayPluginConfiguration._clear_active",
        process_relay_plugin_configuration_clear_active
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.__init__",
        relay_runtime_init
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._plugins_active",
        relay_runtime_plugins_active
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.defer_scope_output",
        relay_runtime_defer_scope_output
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._take_deferred_scope_output",
        relay_runtime_take_deferred_scope_output
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.retain_managed_execution",
        relay_runtime_retain_managed_execution
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.release_managed_execution",
        relay_runtime_release_managed_execution
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.managed_execution_enabled",
        relay_runtime_managed_execution_enabled
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._open_session_scope",
        relay_runtime_open_session_scope
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.ensure_session",
        relay_runtime_ensure_session
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.rotate_session_scope",
        relay_runtime_rotate_session_scope
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.register_subagent",
        relay_runtime_register_subagent
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.unregister_subagent",
        relay_runtime_unregister_subagent
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._forget_subagent",
        relay_runtime_forget_subagent
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._lookup",
        relay_runtime_lookup
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.get_session",
        relay_runtime_get_session
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._session_context",
        relay_runtime_session_context
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.run_in_session",
        relay_runtime_run_in_session
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._run_in_session_untracked",
        relay_runtime_run_in_session_untracked
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.run_in_session_async",
        relay_runtime_run_in_session_async
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._begin_operation",
        relay_runtime_begin_operation
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._end_operation",
        relay_runtime_end_operation
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._operation",
        relay_runtime_operation
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.acquire_operation_lease",
        relay_runtime_acquire_operation_lease
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.apply_tool_request_intercepts",
        relay_runtime_apply_tool_request_intercepts
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._pop_with_drain",
        relay_runtime_pop_with_drain
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._close_scope_handle",
        relay_runtime_close_scope_handle
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.close_session",
        relay_runtime_close_session
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._close_session",
        relay_runtime_close_session_2
    ),
    code!(
        "agent.relay_runtime:RelayRuntime.shutdown",
        relay_runtime_shutdown
    ),
    code!(
        "agent.relay_runtime:RelayRuntime._finish_shutdown",
        relay_runtime_finish_shutdown
    ),
    code!(
        "agent.relay_runtime:NoopRelayRuntime.apply_tool_request_intercepts",
        noop_relay_runtime_apply_tool_request_intercepts
    ),
    code!(
        "agent.relay_runtime:NoopRelayRuntime.retain_managed_execution",
        noop_relay_runtime_retain_managed_execution
    ),
    code!(
        "agent.relay_runtime:NoopRelayRuntime.<lambda>:873",
        noop_relay_runtime_lambda
    ),
    code!(
        "agent.relay_runtime:NoopRelayRuntime.<lambda>:874",
        noop_relay_runtime_lambda_2
    ),
    code!(
        "agent.relay_runtime:RelayHostRegistry.__init__",
        relay_host_registry_init
    ),
    code!(
        "agent.relay_runtime:RelayHostRegistry.for_profile",
        relay_host_registry_for_profile
    ),
    code!(
        "agent.relay_runtime:RelayHostRegistry.shutdown_all",
        relay_host_registry_shutdown_all
    ),
    code!(
        "agent.relay_runtime:ConversationLease.live_runtime",
        conversation_lease_live_runtime
    ),
    code!("agent.relay_runtime:_warn_on_error", warn_on_error),
    code!("agent.relay_runtime:_flag_open_session", flag_open_session),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.__init__",
        relay_session_coordinator_init
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.register_session_initializer",
        relay_session_coordinator_register_session_initializer
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator._prepare_session",
        relay_session_coordinator_prepare_session
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.acquire_conversation",
        relay_session_coordinator_acquire_conversation
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator._open_conversation_session",
        relay_session_coordinator_open_conversation_session
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.begin_turn",
        relay_session_coordinator_begin_turn
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator._maybe_rotate_segment",
        relay_session_coordinator_maybe_rotate_segment
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.end_turn",
        relay_session_coordinator_end_turn
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator._close_turn_scope",
        relay_session_coordinator_close_turn_scope
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator._consume_deferred_close",
        relay_session_coordinator_consume_deferred_close
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.notify_session_compacted",
        relay_session_coordinator_notify_session_compacted
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.has_active_turn",
        relay_session_coordinator_has_active_turn
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator._unregister_active_turn",
        relay_session_coordinator_unregister_active_turn
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.finish_logical_calls",
        relay_session_coordinator_finish_logical_calls
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator._finish_logical_calls",
        relay_session_coordinator_finish_logical_calls_2
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator._reset_turn_context",
        relay_session_coordinator_reset_turn_context
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.release_conversation",
        relay_session_coordinator_release_conversation
    ),
    code!(
        "agent.relay_runtime:RelaySessionCoordinator.finalize_conversation",
        relay_session_coordinator_finalize_conversation
    ),
    code!("agent.relay_runtime:current_turn", current_turn),
    code!("agent.relay_runtime:active_turn", active_turn),
    code!(
        "agent.relay_runtime:current_profile_key",
        current_profile_key
    ),
    code!("agent.relay_runtime:_load_nemo_relay", load_nemo_relay),
    code!(
        "agent.relay_runtime:_configured_plugin_inputs",
        configured_plugin_inputs
    ),
    code!(
        "agent.relay_runtime:_explicit_plugins_toml",
        explicit_plugins_toml
    ),
    code!(
        "agent.relay_runtime:_is_relay_host_conflict",
        is_relay_host_conflict
    ),
    code!(
        "agent.relay_runtime:_resolve_plugin_awaitable",
        resolve_plugin_awaitable
    ),
    code!("agent.relay_runtime:_session_id", session_id),
];
