//! `hermes_cli.observability.shared_metrics_startup` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_startup:latency_bucket`
fn latency_bucket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let elapsed_ms = locals.take("elapsed_ms");
        let value = call(
            world,
            "hermes_cli.observability.shared_metrics_startup:_non_negative_number",
            Args::new([elapsed_ms.clone()]),
        )
        .await?;
        Ok(if value.is_none() {
            Val::None
        } else {
            call(
                world,
                "hermes_cli.observability.shared_metrics_startup:_bucket",
                Args::new([
                    value.clone(),
                    world
                        .look_up("hermes_cli.observability.shared_metrics_startup:_THRESHOLDS_MS")
                        .await?,
                    text("gte_10s"),
                ]),
            )
            .await?
        })
    })
}

/// `hermes_cli.observability.shared_metrics_startup:startup_latency_fields`
fn startup_latency_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.take("surface");
        let elapsed_ms = locals.take("elapsed_ms");
        let bucket = call(
            world,
            "hermes_cli.observability.shared_metrics_startup:latency_bucket",
            Args::new([elapsed_ms.clone()]),
        )
        .await?;
        if (!contains(
            world,
            &world
                .get(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_startup:contract")
                        .await?,
                    "STARTUP_SURFACES",
                )
                .await?,
            &surface,
        )
        .await?)
            || bucket.is_none()
        {
            return Ok(Val::None);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("latency_bucket"), bucket.clone());
            new_1.put(text("surface"), surface.clone());
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics_startup:record_startup_latency`
fn record_startup_latency(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.take("surface");
        let elapsed_ms = locals.take("elapsed_ms");
        let emit = world
            .look_up("hermes_cli.observability.shared_metrics_events:_emit")
            .await?;
        world.call(&emit, "__call__", Args::new([world.get(&world.look_up("hermes_cli.observability.shared_metrics_startup:contract").await?, "STARTUP_LATENCY_MARK").await?, world.look_up("hermes_cli.observability.shared_metrics_startup:startup_latency_fields").await?]).with("surface", surface.clone()).with("elapsed_ms", elapsed_ms.clone())).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_startup:process_started_at`
fn process_started_at(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &psutil,
                                    "Process",
                                    Args::new([call(world, "os:getpid", Args::default()).await?]),
                                )
                                .await?,
                            "create_time",
                            Args::default(),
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

/// `hermes_cli.observability.shared_metrics_startup:_relaunched_in_place`
fn relaunched_in_place(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "os:environ.get",
                    Args::new([world
                        .look_up(
                            "hermes_cli.observability.shared_metrics_startup:RELAUNCHED_PID_ENV",
                        )
                        .await?]),
                )
                .await?,
                &call(
                    world,
                    "builtins:str",
                    Args::new([call(world, "os:getpid", Args::default()).await?]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.observability.shared_metrics_startup:_claim`
fn claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.take("surface");
        let launch_id = locals.take("launch_id");
        let key = Val::tuple([
            call(world, "os:getpid", Args::default()).await?,
            surface.clone(),
            launch_id.clone(),
        ]);
        let scope_1 = world
            .look_up("hermes_cli.observability.shared_metrics_startup:_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if (contains(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_startup:_recorded")
                    .await?,
                &key,
            )
            .await?)
                || (ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("hermes_cli.observability.shared_metrics_startup:_recorded")
                            .await?]),
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_startup:_MAX_RECORDED")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_startup:_recorded")
                        .await?,
                    "add",
                    Args::new([key.clone()]),
                )
                .await?;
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

/// `hermes_cli.observability.shared_metrics_startup:_collection_enabled`
fn collection_enabled(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = world
            .look_up("hermes_cli.observability.relay_shared_metrics:enabled")
            .await?;
        world.call(&enabled, "__call__", Args::default()).await
    })
}

/// `hermes_cli.observability.shared_metrics_startup:_record_since_process_start`
fn record_since_process_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.take("surface");
        let ready_at = locals.take("ready_at");
        let started = call(
            world,
            "hermes_cli.observability.shared_metrics_startup:process_started_at",
            Args::default(),
        )
        .await?;
        if !started.is_none() {
            call(
                world,
                "hermes_cli.observability.shared_metrics_startup:record_startup_latency",
                Args::default().with("surface", surface.clone()).with(
                    "elapsed_ms",
                    op(
                        world,
                        Op::Mul,
                        &call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Float(0.0),
                                op(world, Op::Sub, &ready_at, &started).await?,
                            ]),
                        )
                        .await?,
                        &Val::Int(1000),
                    )
                    .await?,
                ),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_startup:record_process_ready`
fn record_process_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.take("surface");
        let background = locals.take("background");
        let ready_at = call(world, "time:time", Args::default()).await?;
        let mut done_1 = block(async {
if world.is_true(&call(world, "hermes_cli.observability.shared_metrics_startup:_relaunched_in_place", Args::default()).await?).await? || !(world.is_true(&call(world, "hermes_cli.observability.shared_metrics_startup:_claim", Args::new([surface.clone()])).await?).await?) || !(world.is_true(&call(world, "hermes_cli.observability.shared_metrics_startup:_collection_enabled", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::None));
}
if !world.is_true(&background).await? {
call(world, "hermes_cli.observability.shared_metrics_startup:_record_since_process_start", Args::new([surface.clone(), ready_at.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
let context = call(world, "contextvars:copy_context", Args::default()).await?;
world.call(&call(world, "threading:Thread", Args::default().with("target", world.get(&context, "run").await?).with("args", Val::tuple([world.look_up("hermes_cli.observability.shared_metrics_startup:_record_since_process_start").await?, surface.clone(), ready_at.clone()])).with("name", text("hermes-startup-latency")).with("daemon", Val::Bool(true))).await?, "start", Args::default()).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_startup:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("Startup latency for %s not recorded"),
                                surface.clone(),
                            ])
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

/// `hermes_cli.observability.shared_metrics_startup:_launch_key`
fn launch_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let launch_id = locals.take("launch_id");
        Ok(
            if world
                .is_instance(&launch_id, &world.name("builtins:str")?)
                .await?
                && (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([launch_id.clone()])).await?,
                    &world
                        .look_up(
                            "hermes_cli.observability.shared_metrics_startup:_LAUNCH_ID_MAX_LEN",
                        )
                        .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                launch_id.clone()
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_startup:record_rpc_startup_latency`
fn record_rpc_startup_latency(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client_surface = locals.take("client_surface");
        let elapsed_ms = locals.take("elapsed_ms");
        let launch_id = locals.take("launch_id");
        let surface = world
            .call(
                &{
                    let new_1 = NewDict::default();
                    new_1.put(text("desktop"), text("desktop_attach"));
                    new_1.put(text("desktop_attach"), text("desktop_attach"));
                    new_1.put(text("tui"), text("tui"));
                    new_1.done()
                },
                "get",
                Args::new([client_surface.clone()]),
            )
            .await?;
        if !surface.is_none()
            && (!call(
                world,
                "hermes_cli.observability.shared_metrics_startup:latency_bucket",
                Args::new([elapsed_ms.clone()]),
            )
            .await?
            .is_none())
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics_startup:_claim",
                        Args::new([
                            surface.clone(),
                            call(
                                world,
                                "hermes_cli.observability.shared_metrics_startup:_launch_key",
                                Args::new([launch_id.clone()]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            call(
                world,
                "hermes_cli.observability.shared_metrics_startup:record_startup_latency",
                Args::default()
                    .with("surface", surface.clone())
                    .with("elapsed_ms", elapsed_ms.clone()),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_startup:latency_bucket",
        latency_bucket
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:startup_latency_fields",
        startup_latency_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:record_startup_latency",
        record_startup_latency
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:process_started_at",
        process_started_at
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:_relaunched_in_place",
        relaunched_in_place
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:_claim",
        claim
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:_collection_enabled",
        collection_enabled
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:_record_since_process_start",
        record_since_process_start
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:record_process_ready",
        record_process_ready
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:_launch_key",
        launch_key
    ),
    code!(
        "hermes_cli.observability.shared_metrics_startup:record_rpc_startup_latency",
        record_rpc_startup_latency
    ),
];
