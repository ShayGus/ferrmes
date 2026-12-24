//! `agent.monitoring.gateway_health_export` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.monitoring.gateway_health_export:_diagnostic_log_attributes`
fn diagnostic_log_attributes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        call(
            world,
            "agent.monitoring.gateway_health_export:_allowlisted_attrs",
            Args::new([
                event.clone(),
                item(
                    world,
                    &world
                        .get(
                            &world
                                .look_up("agent.monitoring.gateway_health_export:otlp_exporter")
                                .await?,
                            "_KEEP_BY_KIND",
                        )
                        .await?,
                    &text("gateway_diagnostic"),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health_export:GatewayHealthExportRuntime.shutdown`
fn gateway_health_export_runtime_shutdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world.get(&this, "stop_event").await?.is_none() {
            world
                .call(
                    &world.get(&this, "stop_event").await?,
                    "set",
                    Args::default(),
                )
                .await?;
        }
        if !world.get(&this, "thread").await?.is_none() {
            world
                .call(
                    &world.get(&this, "thread").await?,
                    "join",
                    Args::default().with("timeout", Val::Float(0.25)),
                )
                .await?;
        }
        if !world.get(&this, "log_handler").await?.is_none() {
            let scope_1 = call(
                world,
                "agent.monitoring.gateway_health_export:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                world
                    .call(
                        &call(world, "logging:getLogger", Args::default()).await?,
                        "removeHandler",
                        Args::new([world.get(&this, "log_handler").await?]),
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
        let subscribers = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &Val::tuple([
                    world.get(&this, "streamer").await?,
                    world.get(&this, "log_streamer").await?,
                ]),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let item_ = thing_5;
                if !!item_.is_none() {
                    continue;
                }
                all_3.push(item_.clone());
            }
            all_3
        });
        let scope_6 = call(
            world,
            "agent.monitoring.gateway_health_export:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            let bus = world
                .call(
                    &world
                        .look_up("agent.monitoring.gateway_health_export:emitter")
                        .await?,
                    "get_emitter",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &bus,
                    "flush",
                    Args::default().with("timeout", Val::Float(1.0)),
                )
                .await?;
            let mut each_8 = Each::of(world, &subscribers).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let sub = thing_9;
                world
                    .call(&bus, "unsubscribe", Args::new([sub.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let closeables = Shared::of(list({
            let mut all_10 = Vec::new();
            let mut each_11 = Each::of(
                world,
                &Val::tuple([
                    world.get(&this, "streamer").await?,
                    world.get(&this, "log_streamer").await?,
                    world.get(&this, "metric_provider").await?,
                ]),
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let item_ = thing_12;
                if !!item_.is_none() {
                    continue;
                }
                all_10.push(item_.clone());
            }
            all_10
        }));
        let close = world.closure("agent.monitoring.gateway_health_export:GatewayHealthExportRuntime.shutdown.<locals>._close", &[], gateway_health_export_runtime_shutdown_close, vec![], &[("closeables", &closeables)]);
        if world.is_true(&closeables.get()).await? {
            let worker = call(
                world,
                "threading:Thread",
                Args::default()
                    .with("target", close.clone())
                    .with("name", text("hermes-gateway-health-export-shutdown"))
                    .with("daemon", Val::Bool(true)),
            )
            .await?;
            world.call(&worker, "start", Args::default()).await?;
            world
                .call(
                    &worker,
                    "join",
                    Args::default().with("timeout", Val::Float(2.0)),
                )
                .await?;
        }
        let value_13 = Val::None;
        world.set(&this, "streamer", value_13.clone()).await?;
        world.set(&this, "log_streamer", value_13.clone()).await?;
        world
            .set(&this, "metric_provider", value_13.clone())
            .await?;
        world.set(&this, "thread", value_13.clone()).await?;
        world.set(&this, "stop_event", value_13.clone()).await?;
        Ok(Val::None)
    })
}

/// `agent.monitoring.gateway_health_export:GatewayHealthExportRuntime.shutdown.<locals>._close`
fn gateway_health_export_runtime_shutdown_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let closeables = locals.shared("closeables");
        let mut each_1 = Each::of(world, &closeables.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let item_ = thing_2;
            let scope_3 = call(
                world,
                "agent.monitoring.gateway_health_export:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world.call(&item_, "shutdown", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `agent.monitoring.gateway_health_export:_gateway_health_config`
fn gateway_health_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        call(
            world,
            "agent.monitoring.gateway_health_export:_monitoring_section",
            Args::new([config.clone(), text("gateway_health_export")]),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health_export:_enabled`
fn enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = world
                    .call(
                        &call(
                            world,
                            "agent.monitoring.gateway_health_export:_gateway_health_config",
                            Args::new([config.clone()]),
                        )
                        .await?,
                        "get",
                        Args::new([text("enabled")]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    world
                        .call(
                            &world
                                .look_up("agent.monitoring.gateway_health_export:otlp_exporter")
                                .await?,
                            "is_enabled",
                            Args::new([config.clone()]),
                        )
                        .await?
                } else {
                    first_1
                }
            }]),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health_export:_exporter_kwargs`
fn exporter_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let signal = locals.take("signal");
        let otlp = call(
            world,
            "agent.monitoring.gateway_health_export:_otlp_config",
            Args::new([config.clone()]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("endpoint"),
                call(
                    world,
                    "agent.monitoring.gateway_health_export:_signal_endpoint",
                    Args::new([
                        call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&otlp, "get", Args::new([text("endpoint")]))
                                .await?]),
                        )
                        .await?,
                        signal.clone(),
                    ]),
                )
                .await?,
            );
            new_1.put(text("headers"), {
                let first_2 = call(
                    world,
                    "agent.monitoring.gateway_health_export:_resolve_headers",
                    Args::new([world
                        .call(&otlp, "get", Args::new([text("headers_env")]))
                        .await?]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::None
                }
            });
            new_1.done()
        })
    })
}

/// `agent.monitoring.gateway_health_export:<lambda>:122`
fn lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "os:environ.get", Args::new([text("INVOCATION_ID")])).await?)
    })
}

/// `agent.monitoring.gateway_health_export:<lambda>:123`
fn lambda_2(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(world, "os:environ.get", Args::new([text("S6_CMD_ARG0")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "os:environ.get", Args::new([text("S6_VERSION")])).await?
            }
        })
    })
}

/// `agent.monitoring.gateway_health_export:<lambda>:124`
fn lambda_3(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(world, "os:environ.get", Args::new([text("container")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "posixpath:exists", Args::new([text("/.dockerenv")])).await?
            }
        })
    })
}

/// `agent.monitoring.gateway_health_export:<lambda>:125`
fn lambda_4(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "os:environ.get", Args::new([text("LAUNCHD_SOCKET")])).await?)
    })
}

/// `agent.monitoring.gateway_health_export:_supervision_mode`
fn supervision_mode(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("agent.monitoring.gateway_health_export:_SUPERVISION_DETECTORS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let mode = part_5;
                let detect = part_6;
                if !(world
                    .is_true(&world.call(&detect, "__call__", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                found_1 = Some(mode.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => text("manual"),
            }
        })
    })
}

/// `agent.monitoring.gateway_health_export:_read_gateway_snapshot`
fn read_gateway_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let mut runtime = Val::None;
        let mut done_1 = block(async {
            let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
            runtime = {
                let first_2 = world
                    .call(&read_runtime_status, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    runtime = NewDict::default().done();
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
            "agent.monitoring.gateway_health_export:build_gateway_health_snapshot",
            Args::new([runtime.clone()])
                .with("gateway_running", Val::Bool(true))
                .with(
                    "profile",
                    call(
                        world,
                        "agent.monitoring.gateway_health_export:_profile",
                        Args::default(),
                    )
                    .await?,
                )
                .with(
                    "install_id",
                    call(
                        world,
                        "agent.monitoring.gateway_health_export:_install_id",
                        Args::new([config.clone()]),
                    )
                    .await?,
                )
                .with(
                    "version",
                    call(
                        world,
                        "agent.monitoring.gateway_health_export:_version",
                        Args::default(),
                    )
                    .await?,
                )
                .with(
                    "supervision_mode",
                    call(
                        world,
                        "agent.monitoring.gateway_health_export:_supervision_mode",
                        Args::default(),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health_export:_read_cron_snapshot`
fn read_cron_snapshot(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let build_cron_health_snapshot = world
            .look_up("agent.monitoring.cron_health:build_cron_health_snapshot")
            .await?;
        world
            .call(&build_cron_health_snapshot, "__call__", Args::default())
            .await
    })
}

/// `agent.monitoring.gateway_health_export:_count`
fn count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let failure_msg = locals.take("failure_msg");
        let module = locals.take("module");
        let read = locals.take("read");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(0),
                        call(
                            world,
                            "builtins:int",
                            Args::new([world
                                .call(
                                    &read,
                                    "__call__",
                                    Args::new([call(
                                        world,
                                        "importlib:import_module",
                                        Args::new([module.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?]),
                        )
                        .await?,
                    ]),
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
                            &world
                                .look_up("agent.monitoring.gateway_health_export:logger")
                                .await?,
                            "debug",
                            Args::new([failure_msg.clone()]).with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Int(0)));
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

/// `agent.monitoring.gateway_health_export:_read_background_work_count`
fn read_background_work_count(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(world, Op::Add, &call(world, "agent.monitoring.gateway_health_export:_count", Args::new([text("background-work async-delegation count failed"), text("agent.subagents.background"), world.closure("agent.monitoring.gateway_health_export:_read_background_work_count.<locals>.<lambda>", &[], read_background_work_count_lambda, vec![Param { name: "m", kind: "", default: None }], &[])])).await?, &call(world, "agent.monitoring.gateway_health_export:_count", Args::new([text("background-work process-registry count failed"), text("terminal_backends.process_registry"), world.closure("agent.monitoring.gateway_health_export:_read_background_work_count.<locals>.<lambda>", &[], read_background_work_count_lambda_2, vec![Param { name: "m", kind: "", default: None }], &[])])).await?).await
    })
}

/// `agent.monitoring.gateway_health_export:_read_background_work_count.<locals>.<lambda>`
fn read_background_work_count_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(world.call(&m, "active_task_count", Args::default()).await?)
    })
}

/// `agent.monitoring.gateway_health_export:_read_background_work_count.<locals>.<lambda>`
fn read_background_work_count_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(world
            .call(
                &world.get(&m, "process_registry").await?,
                "count_running",
                Args::default(),
            )
            .await?)
    })
}

/// `agent.monitoring.gateway_health_export:_read_background_delegations_count`
fn read_background_delegations_count(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(world, "agent.monitoring.gateway_health_export:_count", Args::new([text("background-delegations count failed"), text("agent.subagents.background"), world.closure("agent.monitoring.gateway_health_export:_read_background_delegations_count.<locals>.<lambda>", &[], read_background_delegations_count_lambda, vec![Param { name: "m", kind: "", default: None }], &[])])).await
    })
}

/// `agent.monitoring.gateway_health_export:_read_background_delegations_count.<locals>.<lambda>`
fn read_background_delegations_count_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(world.call(&m, "active_count", Args::default()).await?)
    })
}

/// `agent.monitoring.gateway_health_export:_read_runtime_snapshot`
fn read_runtime_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let events_only = locals.take("events_only");
        let gateway_snapshot = call(
            world,
            "agent.monitoring.gateway_health_export:_read_gateway_snapshot",
            Args::new([config.clone()]),
        )
        .await?;
        let base = if world
            .is_true(&world.get(&gateway_snapshot, "metrics").await?)
            .await?
        {
            call(
                world,
                "builtins:dict",
                Args::new([world
                    .get(
                        &item(
                            world,
                            &world.get(&gateway_snapshot, "metrics").await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "attributes",
                    )
                    .await?]),
            )
            .await?
        } else {
            NewDict::default().done()
        };
        let mut exc = Val::None;
        let mut done_1 = block(async {
let mut each_2 = Each::of(world, &Val::tuple([Val::tuple([text("hermes.gateway.background_work"), world.look_up("agent.monitoring.gateway_health_export:_read_background_work_count").await?]), Val::tuple([text("hermes.gateway.background_delegations"), world.look_up("agent.monitoring.gateway_health_export:_read_background_delegations_count").await?])])).await?;
while let Some(thing_3) = each_2.next(world).await? {
let [part_4, part_5] = unpack(world, &thing_3).await?;
let name = part_4;
let read = part_5;
world.call(&world.get(&gateway_snapshot, "metrics").await?, "append", Args::new([call(world, "agent.monitoring.gateway_health_export:GatewayMetric", Args::default().with("name", name.clone()).with("value", world.call(&read, "__call__", Args::default()).await?).with("attributes", base.clone())).await?])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_6.clone());
                done_1 = block(async {
world.call(&world.look_up("agent.monitoring.gateway_health_export:logger").await?, "warning", Args::new([text("background-work snapshot unavailable; metric not exported (error_type=%s)"), world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?])).await?;
world.call(&world.look_up("agent.monitoring.gateway_health_export:logger").await?, "debug", Args::new([text("background-work snapshot traceback")]).with("exc_info", error_6.clone())).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_7 = block(async {
            if !world.is_true(&events_only).await? {
                world
                    .call(
                        &world.get(&gateway_snapshot, "metrics").await?,
                        "extend",
                        Args::new([call(
                            world,
                            "agent.monitoring.gateway_health_export:build_memory_health_metrics",
                            Args::new([base.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_8.clone());
                done_7 = block(async {
world.call(&world.look_up("agent.monitoring.gateway_health_export:logger").await?, "warning", Args::new([text("memory health snapshot unavailable; previous-exit and memory-pressure gauges not exported (error_type=%s)"), world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?])).await?;
world.call(&world.look_up("agent.monitoring.gateway_health_export:logger").await?, "debug", Args::new([text("memory health snapshot traceback")]).with("exc_info", error_8.clone())).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_9 = block(async {
            world
                .call(
                    &world.get(&gateway_snapshot, "metrics").await?,
                    "extend",
                    Args::new([world
                        .get(
                            &call(
                                world,
                                "agent.monitoring.gateway_health_export:_read_cron_snapshot",
                                Args::default(),
                            )
                            .await?,
                            "metrics",
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_10.clone());
                done_9 = block(async {
world.call(&world.look_up("agent.monitoring.gateway_health_export:logger").await?, "warning", Args::new([text("cron health snapshot unavailable; cron telemetry not exported (error_type=%s)"), world.get(&call(world, "builtins:type", Args::new([exc.clone()])).await?, "__name__").await?])).await?;
world.call(&world.look_up("agent.monitoring.gateway_health_export:logger").await?, "debug", Args::new([text("cron health snapshot traceback")]).with("exc_info", error_10.clone())).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(gateway_snapshot.clone())
    })
}

/// `agent.monitoring.gateway_health_export:_emit_snapshot_events`
fn emit_snapshot_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "agent.monitoring.gateway_health_export:_gateway_health_config",
                            Args::new([config.clone()]),
                        )
                        .await?,
                        "get",
                        Args::new([text("diagnostic_events_enabled"), Val::Bool(true)]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &world
                    .get(
                        &call(
                            world,
                            "agent.monitoring.gateway_health_export:_read_runtime_snapshot",
                            Args::new([config.clone()]).with("events_only", Val::Bool(true)),
                        )
                        .await?,
                        "events",
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let event = thing_3;
                world
                    .call(
                        &world
                            .look_up("agent.monitoring.gateway_health_export:emitter")
                            .await?,
                        "emit",
                        Args::new([event.clone()]),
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
                            &world
                                .look_up("agent.monitoring.gateway_health_export:logger")
                                .await?,
                            "debug",
                            Args::new([text("gateway health snapshot emit failed")])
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

/// `agent.monitoring.gateway_health_export:_start_metric_provider`
fn start_metric_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.shared("config");
        let sdk = locals.take("sdk");
        let exporter = world
            .call(
                &item(world, &sdk, &text("OTLPMetricExporter")).await?,
                "__call__",
                Args::default()
                    .all_named(
                        &call(
                            world,
                            "agent.monitoring.gateway_health_export:_exporter_kwargs",
                            Args::new([config.get(), text("metrics")]),
                        )
                        .await?,
                        world,
                    )
                    .await?,
            )
            .await?;
        let interval_ms = op(
            world,
            Op::Mul,
            &call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(5),
                    call(
                        world,
                        "builtins:int",
                        Args::new([world
                            .call(
                                &call(
                                    world,
                                    "agent.monitoring.gateway_health_export:_gateway_health_config",
                                    Args::new([config.get()]),
                                )
                                .await?,
                                "get",
                                Args::new([text("export_interval_seconds"), Val::Int(60)]),
                            )
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?,
            &Val::Int(1000),
        )
        .await?;
        let reader = world
            .call(
                &item(world, &sdk, &text("PeriodicExportingMetricReader")).await?,
                "__call__",
                Args::new([exporter.clone()]).with("export_interval_millis", interval_ms.clone()),
            )
            .await?;
        let resource = world
            .call(
                &item(world, &sdk, &text("Resource")).await?,
                "create",
                Args::new([call(
                    world,
                    "agent.monitoring.gateway_health_export:_runtime_resource_attributes",
                    Args::new([config.get()]).with("telemetry_scope", text("gateway_health")),
                )
                .await?]),
            )
            .await?;
        let provider = world
            .call(
                &item(world, &sdk, &text("MeterProvider")).await?,
                "__call__",
                Args::default()
                    .with("metric_readers", list(vec![reader.clone()]))
                    .with("resource", resource.clone()),
            )
            .await?;
        let meter = world
            .call(
                &provider,
                "get_meter",
                Args::new([text("hermes.gateway.health")]),
            )
            .await?;
        let observation = Shared::of(item(world, &sdk, &text("Observation")).await?);
        let callback = world.closure(
            "agent.monitoring.gateway_health_export:_start_metric_provider.<locals>.callback",
            &[],
            start_metric_provider_callback,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[("Observation", &observation), ("config", &config)],
        );
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.monitoring.gateway_health_export:_OBSERVABLE_METRIC_NAMES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let metric_name = thing_2;
            world
                .call(
                    &meter,
                    "create_observable_gauge",
                    Args::new([metric_name.clone()]).with(
                        "callbacks",
                        list(vec![
                            world
                                .call(&callback, "__call__", Args::new([metric_name.clone()]))
                                .await?,
                        ]),
                    ),
                )
                .await?;
        }
        Ok(provider.clone())
    })
}

/// `agent.monitoring.gateway_health_export:_start_metric_provider.<locals>.callback`
fn start_metric_provider_callback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.shared("name");
        let observation = locals.shared("Observation");
        let config = locals.shared("config");
        let cb = world.closure("agent.monitoring.gateway_health_export:_start_metric_provider.<locals>.callback.<locals>._cb", &[], start_metric_provider_callback_cb, vec![Param { name: "_options", kind: "", default: Some(Val::None) }], &[("Observation", &observation), ("config", &config), ("name", &name)]);
        Ok(cb.clone())
    })
}

/// `agent.monitoring.gateway_health_export:_start_metric_provider.<locals>.callback.<locals>._cb`
fn start_metric_provider_callback_cb(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let observation = locals.shared("Observation");
        let config = locals.shared("config");
        let name = locals.shared("name");
        let mut done_1 = block(async {
            return Ok(Flow::Return(list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .get(
                            &call(
                                world,
                                "agent.monitoring.gateway_health_export:_read_runtime_snapshot",
                                Args::new([config.get()]),
                            )
                            .await?,
                            "metrics",
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let m = thing_4;
                    if !(equal(world, &world.get(&m, "name").await?, &name.get()).await?) {
                        continue;
                    }
                    all_2.push(
                        world
                            .call(
                                &observation.get(),
                                "__call__",
                                Args::new([
                                    world.get(&m, "value").await?,
                                    world.get(&m, "attributes").await?,
                                ]),
                            )
                            .await?,
                    );
                }
                all_2
            })));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("agent.monitoring.gateway_health_export:logger")
                                .await?,
                            "debug",
                            Args::new([text("gateway metric callback failed")])
                                .with("exc_info", error_5.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `agent.monitoring.gateway_health_export:_severity_number`
fn severity_number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sdk = locals.take("sdk");
        let severity = locals.take("severity");
        call(
            world,
            "builtins:getattr",
            Args::new([
                item(world, &sdk, &text("SeverityNumber")).await?,
                world
                    .call(
                        &world
                            .look_up("agent.monitoring.gateway_health_export:_SEVERITY_NAMES")
                            .await?,
                        "get",
                        Args::new([
                            world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_1 = severity.clone();
                                            if world.is_true(&first_1).await? {
                                                first_1
                                            } else {
                                                text("warning")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            text("WARN"),
                        ]),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health_export:GatewayDiagnosticLogStreamer.__init__`
fn gateway_diagnostic_log_streamer_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let config = locals.take("config");
        let sdk = locals.take("sdk");
        let resource = world
            .call(
                &item(world, &sdk, &text("Resource")).await?,
                "create",
                Args::new([call(
                    world,
                    "agent.monitoring.gateway_health_export:_runtime_resource_attributes",
                    Args::new([config.clone()])
                        .with("telemetry_scope", text("gateway_diagnostics")),
                )
                .await?]),
            )
            .await?;
        world
            .set(
                &this,
                "_provider",
                world
                    .call(
                        &item(world, &sdk, &text("LoggerProvider")).await?,
                        "__call__",
                        Args::default().with("resource", resource.clone()),
                    )
                    .await?,
            )
            .await?;
        world.set(&this, "_processor", world.call(&item(world, &sdk, &text("BatchLogRecordProcessor")).await?, "__call__", Args::new([world.call(&item(world, &sdk, &text("OTLPLogExporter")).await?, "__call__", Args::default().all_named(&call(world, "agent.monitoring.gateway_health_export:_exporter_kwargs", Args::new([config.clone(), text("logs")])).await?, world).await?).await?])).await?).await?;
        world
            .call(
                &world.get(&this, "_provider").await?,
                "add_log_record_processor",
                Args::new([world.get(&this, "_processor").await?]),
            )
            .await?;
        world
            .set(
                &this,
                "_logger",
                world
                    .call(
                        &world.get(&this, "_provider").await?,
                        "get_logger",
                        Args::new([text("hermes.gateway.diagnostics")]),
                    )
                    .await?,
            )
            .await?;
        world.set(&this, "_sdk", sdk.clone()).await?;
        world.set(&this, "exported", Val::Int(0)).await?;
        Ok(Val::None)
    })
}

/// `agent.monitoring.gateway_health_export:GatewayDiagnosticLogStreamer.__call__`
fn gateway_diagnostic_log_streamer_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let batch = locals.take("batch");
        let sdk = world.get(&this, "_sdk").await?;
        let mut each_1 = Each::of(world, &batch).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ev = thing_2;
            if !equal(
                world,
                &world.call(&ev, "get", Args::new([text("event")])).await?,
                &text("gateway_diagnostic"),
            )
            .await?
            {
                continue;
            }
            let source_logger = call(
                world,
                "agent.monitoring.gateway_health_export:source_logger_for_export",
                Args::new([world
                    .call(&ev, "get", Args::new([text("source_logger")]))
                    .await?]),
            )
            .await?;
            let otel_logger = if !source_logger.is_none() {
                world
                    .call(
                        &world.get(&this, "_provider").await?,
                        "get_logger",
                        Args::new([source_logger.clone()]),
                    )
                    .await?
            } else {
                world.get(&this, "_logger").await?
            };
            world.call(&otel_logger, "emit", Args::new([world.call(&item(world, &sdk, &text("LogRecord")).await?, "__call__", Args::default().with("timestamp", world.call(&ev, "get", Args::new([text("ts_ns")])).await?).with("trace_id", item(world, &sdk, &text("INVALID_TRACE_ID")).await?).with("span_id", item(world, &sdk, &text("INVALID_SPAN_ID")).await?).with("trace_flags", world.get(&item(world, &sdk, &text("TraceFlags")).await?, "DEFAULT").await?).with("severity_text", world.call(&call(world, "builtins:str", Args::new([{ let first_3 = world.call(&ev, "get", Args::new([text("severity")])).await?;
if world.is_true(&first_3).await? { first_3 } else { text("warning") } }])).await?, "upper", Args::default()).await?).with("severity_number", call(world, "agent.monitoring.gateway_health_export:_severity_number", Args::new([sdk.clone(), world.call(&ev, "get", Args::new([text("severity")])).await?])).await?).with("body", call(world, "agent.monitoring.gateway_health_export:redact_bounded", Args::new([text("gateway diagnostic")])).await?).with("attributes", call(world, "agent.monitoring.gateway_health_export:_diagnostic_log_attributes", Args::new([ev.clone()])).await?)).await?])).await?;
            let own_4 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_4, "exported").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_4, "exported", new).await?;
        }
        Ok(Val::None)
    })
}

/// `agent.monitoring.gateway_health_export:_gateway_health_event`
fn gateway_health_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ev = locals.take("ev");
        Ok(Val::Bool(
            contains(
                world,
                &set(world, vec![text("gateway_health"), text("cron_execution")]).await?,
                &world.call(&ev, "get", Args::new([text("event")])).await?,
            )
            .await?,
        ))
    })
}

/// `agent.monitoring.gateway_health_export:_fail`
fn fail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runtime = locals.take("runtime");
        let log = locals.take("log");
        let msg = locals.take("msg");
        let reason = locals.take("reason");
        world
            .call(
                &log,
                "__call__",
                Args::new([msg.clone()]).with("exc_info", Val::Bool(true)),
            )
            .await?;
        world.call(&runtime, "shutdown", Args::default()).await?;
        call(
            world,
            "agent.monitoring.gateway_health_export:GatewayHealthExportRuntime",
            Args::default()
                .with("enabled", Val::Bool(false))
                .with("reason", reason.clone()),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health_export:start_gateway_health_export`
fn start_gateway_health_export(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.shared("config");
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.monitoring.gateway_health_export:_enabled",
                    Args::new([config.get()]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "agent.monitoring.gateway_health_export:GatewayHealthExportRuntime",
                Args::default()
                    .with("enabled", Val::Bool(false))
                    .with("reason", text("disabled")),
            )
            .await;
        }
        let gh = call(
            world,
            "agent.monitoring.gateway_health_export:_gateway_health_config",
            Args::new([config.get()]),
        )
        .await?;
        let metrics_on = world
            .call(
                &gh,
                "get",
                Args::new([text("metrics_enabled"), Val::Bool(true)]),
            )
            .await?;
        let diagnostics_on = world
            .call(
                &gh,
                "get",
                Args::new([text("diagnostic_events_enabled"), Val::Bool(true)]),
            )
            .await?;
        let runtime = call(
            world,
            "agent.monitoring.gateway_health_export:GatewayHealthExportRuntime",
            Args::default()
                .with("enabled", Val::Bool(true))
                .with("reason", text("enabled")),
        )
        .await?;
        let mut sdk = Val::None;
        if world.is_true(&metrics_on).await? || world.is_true(&diagnostics_on).await? {
            let mut done_1 = block(async {
                sdk = world
                    .call(
                        &world
                            .look_up("agent.monitoring.gateway_health_export:otlp_exporter")
                            .await?,
                        "_require_sdk",
                        Args::new([world
                            .look_up("agent.monitoring.gateway_health_export:_METRICS_SDK")
                            .await?])
                        .with("auto_install", Val::Bool(true)),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
world.call(&world.look_up("agent.monitoring.gateway_health_export:logger").await?, "warning", Args::new([text("monitoring.gateway_health_export.enabled but OTLP SDK is unavailable; install 'hermes-agent[otlp]'")]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(call(world, "agent.monitoring.gateway_health_export:GatewayHealthExportRuntime", Args::default().with("enabled", Val::Bool(false)).with("reason", text("otlp_unavailable"))).await?));
}).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world.is_true(&metrics_on).await? && !sdk.is_none() {
            let mut done_3 = block(async {
                world
                    .set(
                        &runtime,
                        "metric_provider",
                        call(
                            world,
                            "agent.monitoring.gateway_health_export:_start_metric_provider",
                            Args::new([config.get(), sdk.clone()]),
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
                    done_3 = block(async {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "agent.monitoring.gateway_health_export:_fail",
                                Args::new([
                                    runtime.clone(),
                                    world
                                        .get(
                                            &world
                                                .look_up(
                                                    "agent.monitoring.gateway_health_export:logger",
                                                )
                                                .await?,
                                            "warning",
                                        )
                                        .await?,
                                    text("gateway health OTLP metrics failed to start"),
                                    text("metrics_start_failed"),
                                ]),
                            )
                            .await?,
                        ));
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
        if world.is_true(&diagnostics_on).await? && !sdk.is_none() {
            let mut done_5 = block(async {
world.set(&runtime, "streamer", world.call(&world.look_up("agent.monitoring.gateway_health_export:otlp_exporter").await?, "start_streaming", Args::new([config.get()]).with("event_filter", world.look_up("agent.monitoring.gateway_health_export:_gateway_health_event").await?)).await?).await?;
if world.get(&runtime, "streamer").await?.is_none() {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("gateway health span streamer did not start")])).await?).await);
}
let log_streamer = call(world, "agent.monitoring.gateway_health_export:GatewayDiagnosticLogStreamer", Args::new([config.get(), sdk.clone()])).await?;
world.call(&world.call(&world.look_up("agent.monitoring.gateway_health_export:emitter").await?, "get_emitter", Args::default()).await?, "subscribe", Args::new([log_streamer.clone()])).await?;
world.set(&runtime, "log_streamer", log_streamer.clone()).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "agent.monitoring.gateway_health_export:_fail",
                                Args::new([
                                    runtime.clone(),
                                    world
                                        .get(
                                            &world
                                                .look_up(
                                                    "agent.monitoring.gateway_health_export:logger",
                                                )
                                                .await?,
                                            "debug",
                                        )
                                        .await?,
                                    text("gateway diagnostic OTLP export failed to start"),
                                    text("diagnostics_start_failed"),
                                ]),
                            )
                            .await?,
                        ));
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut done_7 = block(async {
            if world.is_true(&diagnostics_on).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &gh,
                                "get",
                                Args::new([text("warning_error_events_enabled"), Val::Bool(true)]),
                            )
                            .await?,
                    )
                    .await?
            {
                let handler = call(
                    world,
                    "agent.monitoring.gateway_health_export:GatewayDiagnosticLogHandler",
                    Args::default()
                        .with(
                            "profile",
                            call(
                                world,
                                "agent.monitoring.gateway_health_export:_profile",
                                Args::default(),
                            )
                            .await?,
                        )
                        .with(
                            "version",
                            call(
                                world,
                                "agent.monitoring.gateway_health_export:_version",
                                Args::default(),
                            )
                            .await?,
                        ),
                )
                .await?;
                let root = call(world, "logging:getLogger", Args::default()).await?;
                if !contains(world, &world.get(&root, "handlers").await?, &handler).await? {
                    world
                        .call(&root, "addHandler", Args::new([handler.clone()]))
                        .await?;
                }
                world.set(&runtime, "log_handler", handler.clone()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_7 = block(async {
                    world
                        .call(
                            &world
                                .look_up("agent.monitoring.gateway_health_export:logger")
                                .await?,
                            "debug",
                            Args::new([text("gateway diagnostic log handler failed to attach")])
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
        if world.is_true(&diagnostics_on).await? {
            let mut done_9 = block(async {
call(world, "agent.monitoring.gateway_health_export:_emit_snapshot_events", Args::new([config.get()])).await?;
let value_10 = call(world, "threading:Event", Args::default()).await?;
let stop_event = Shared::of(value_10.clone());
world.set(&runtime, "stop_event", value_10.clone()).await?;
let interval = Shared::of(call(world, "builtins:max", Args::new([Val::Int(5), call(world, "builtins:int", Args::new([world.call(&gh, "get", Args::new([text("logs_export_interval_seconds"), Val::Int(5)])).await?])).await?])).await?);
let run = world.closure("agent.monitoring.gateway_health_export:start_gateway_health_export.<locals>._run", &[], start_gateway_health_export_run, vec![], &[("config", &config), ("interval", &interval), ("stop_event", &stop_event)]);
let thread = call(world, "threading:Thread", Args::default().with("target", run.clone()).with("name", text("hermes-gateway-health-export")).with("daemon", Val::Bool(true))).await?;
world.call(&thread, "start", Args::default()).await?;
world.set(&runtime, "thread", thread.clone()).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_11) = &done_9 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                    done_9 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("agent.monitoring.gateway_health_export:logger")
                                    .await?,
                                "debug",
                                Args::new([text("gateway health snapshot thread failed to start")])
                                    .with("exc_info", error_11.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(runtime.clone())
    })
}

/// `agent.monitoring.gateway_health_export:start_gateway_health_export.<locals>._run`
fn start_gateway_health_export_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.shared("config");
        let interval = locals.shared("interval");
        let stop_event = locals.shared("stop_event");
        while !(world
            .is_true(
                &world
                    .call(&stop_event.get(), "wait", Args::new([interval.get()]))
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "agent.monitoring.gateway_health_export:_emit_snapshot_events",
                Args::new([config.get()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.monitoring.gateway_health_export:_diagnostic_log_attributes",
        diagnostic_log_attributes
    ),
    code!(
        "agent.monitoring.gateway_health_export:GatewayHealthExportRuntime.shutdown",
        gateway_health_export_runtime_shutdown
    ),
    code!(
        "agent.monitoring.gateway_health_export:_gateway_health_config",
        gateway_health_config
    ),
    code!("agent.monitoring.gateway_health_export:_enabled", enabled),
    code!(
        "agent.monitoring.gateway_health_export:_exporter_kwargs",
        exporter_kwargs
    ),
    code!(
        "agent.monitoring.gateway_health_export:<lambda>:122",
        lambda
    ),
    code!(
        "agent.monitoring.gateway_health_export:<lambda>:123",
        lambda_2
    ),
    code!(
        "agent.monitoring.gateway_health_export:<lambda>:124",
        lambda_3
    ),
    code!(
        "agent.monitoring.gateway_health_export:<lambda>:125",
        lambda_4
    ),
    code!(
        "agent.monitoring.gateway_health_export:_supervision_mode",
        supervision_mode
    ),
    code!(
        "agent.monitoring.gateway_health_export:_read_gateway_snapshot",
        read_gateway_snapshot
    ),
    code!(
        "agent.monitoring.gateway_health_export:_read_cron_snapshot",
        read_cron_snapshot
    ),
    code!("agent.monitoring.gateway_health_export:_count", count),
    code!(
        "agent.monitoring.gateway_health_export:_read_background_work_count",
        read_background_work_count
    ),
    code!(
        "agent.monitoring.gateway_health_export:_read_background_delegations_count",
        read_background_delegations_count
    ),
    code!(
        "agent.monitoring.gateway_health_export:_read_runtime_snapshot",
        read_runtime_snapshot
    ),
    code!(
        "agent.monitoring.gateway_health_export:_emit_snapshot_events",
        emit_snapshot_events
    ),
    code!(
        "agent.monitoring.gateway_health_export:_start_metric_provider",
        start_metric_provider
    ),
    code!(
        "agent.monitoring.gateway_health_export:_severity_number",
        severity_number
    ),
    code!(
        "agent.monitoring.gateway_health_export:GatewayDiagnosticLogStreamer.__init__",
        gateway_diagnostic_log_streamer_init
    ),
    code!(
        "agent.monitoring.gateway_health_export:GatewayDiagnosticLogStreamer.__call__",
        gateway_diagnostic_log_streamer_call
    ),
    code!(
        "agent.monitoring.gateway_health_export:_gateway_health_event",
        gateway_health_event
    ),
    code!("agent.monitoring.gateway_health_export:_fail", fail),
    code!(
        "agent.monitoring.gateway_health_export:start_gateway_health_export",
        start_gateway_health_export
    ),
];
