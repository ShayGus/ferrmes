//! `hermes_cli.gateway_runtime_progress` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_runtime_progress:_starting_owner_pid`
fn starting_owner_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let homes = locals.take("homes");
        let child = locals.take("child");
        let get_running_pid = world.look_up("gateway.status:get_running_pid").await?;
        let mut pid = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([homes.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let home = thing_2;
            if !{
                pid = world
                    .call(
                        &get_running_pid,
                        "__call__",
                        Args::new([op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "hermes_cli.gateway_runtime_progress:Path",
                                Args::new([home.clone()]),
                            )
                            .await?,
                            &text("gateway.pid"),
                        )
                        .await?])
                        .with("cleanup_stale", Val::Bool(false)),
                    )
                    .await?;
                pid.clone()
            }
            .is_none()
            {
                return Ok(pid.clone());
            }
        }
        call(
            world,
            "builtins:getattr",
            Args::new([child.clone(), text("pid"), Val::None]),
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime_progress:_cpu_seconds`
fn cpu_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let psutil = world.look_up("psutil").await?;
        let mut times = Val::None;
        let mut done_1 = block(async {
            times = world
                .call(
                    &world
                        .call(&psutil, "Process", Args::new([pid.clone()]))
                        .await?,
                    "cpu_times",
                    Args::default(),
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
        op(
            world,
            Op::Add,
            &world.get(&times, "user").await?,
            &world.get(&times, "system").await?,
        )
        .await
    })
}

/// `hermes_cli.gateway_runtime_progress:StartRunway.__init__`
fn start_runway_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut timeout = locals.take("timeout");
        let default = locals.take("default");
        world
            .set(&this, "_adaptive", Val::Bool(timeout.is_none()))
            .await?;
        timeout = if timeout.is_none() {
            default.clone()
        } else {
            timeout.clone()
        };
        if !(world
            .is_true(&call(world, "math:isfinite", Args::new([timeout.clone()])).await?)
            .await?)
            || (ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("timeout must be finite and positive")]),
                )
                .await?,
            )
            .await);
        }
        let now = call(world, "time:monotonic", Args::default()).await?;
        world
            .set(&this, "deadline", op(world, Op::Add, &now, &timeout).await?)
            .await?;
        world
            .set(
                &this,
                "_cap",
                op(
                    world,
                    Op::Add,
                    &now,
                    &call(
                        world,
                        "builtins:max",
                        Args::new([
                            timeout.clone(),
                            world
                                .look_up("hermes_cli.gateway_runtime_progress:MAX_ADAPTIVE_TIMEOUT")
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
        world.set(&this, "_window", Val::None).await?;
        world.set(&this, "_sampled", Val::Float(0.0)).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.gateway_runtime_progress:StartRunway.extend`
fn start_runway_extend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let homes = locals.take("homes");
        let child = locals.take("child");
        let now = call(world, "time:monotonic", Args::default()).await?;
        let throttled = Val::Bool(
            (ordered(
                world,
                &op(world, Op::Sub, &now, &world.get(&this, "_sampled").await?).await?,
                &world
                    .look_up("hermes_cli.gateway_runtime_progress:_SAMPLE_EVERY_S")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                && (ordered(
                    world,
                    &now,
                    &world.get(&this, "deadline").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?),
        );
        if !(world.is_true(&world.get(&this, "_adaptive").await?).await?)
            || (!world.is_true(&homes).await? && child.is_none())
            || world.is_true(&throttled).await?
        {
            return world.get(&this, "deadline").await;
        }
        world.set(&this, "_sampled", now.clone()).await?;
        let pid = call(
            world,
            "hermes_cli.gateway_runtime_progress:_starting_owner_pid",
            Args::new([homes.clone(), child.clone()]),
        )
        .await?;
        let cpu = if !pid.is_none() {
            call(
                world,
                "hermes_cli.gateway_runtime_progress:_cpu_seconds",
                Args::new([pid.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        if pid.is_none()
            || cpu.is_none()
            || (world.get(&this, "_window").await?.is_none())
            || (!equal(
                world,
                &item(world, &world.get(&this, "_window").await?, &Val::Int(0)).await?,
                &pid,
            )
            .await?)
        {
            world
                .set(
                    &this,
                    "_window",
                    if !pid.is_none() && !cpu.is_none() {
                        Val::tuple([pid.clone(), now.clone(), cpu.clone()])
                    } else {
                        Val::None
                    },
                )
                .await?;
        } else if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &now,
                &item(world, &world.get(&this, "_window").await?, &Val::Int(1)).await?,
            )
            .await?,
            &world
                .look_up("hermes_cli.gateway_runtime_progress:PROGRESS_WINDOW_S")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            if ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &cpu,
                    &item(world, &world.get(&this, "_window").await?, &Val::Int(2)).await?,
                )
                .await?,
                &world
                    .look_up("hermes_cli.gateway_runtime_progress:_MIN_CPU_PER_WINDOW_S")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                world
                    .set(
                        &this,
                        "deadline",
                        call(
                            world,
                            "builtins:min",
                            Args::new([
                                world.get(&this, "_cap").await?,
                                call(
                                    world,
                                    "builtins:max",
                                    Args::new([
                                        world.get(&this, "deadline").await?,
                                        op(
                                            world,
                                            Op::Add,
                                            &now,
                                            &world
                                                .look_up(
                                                    "hermes_cli.gateway_runtime_progress:_LEAD_S",
                                                )
                                                .await?,
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
            }
            world
                .set(
                    &this,
                    "_window",
                    Val::tuple([pid.clone(), now.clone(), cpu.clone()]),
                )
                .await?;
        }
        world.get(&this, "deadline").await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_runtime_progress:_starting_owner_pid",
        starting_owner_pid
    ),
    code!(
        "hermes_cli.gateway_runtime_progress:_cpu_seconds",
        cpu_seconds
    ),
    code!(
        "hermes_cli.gateway_runtime_progress:StartRunway.__init__",
        start_runway_init
    ),
    code!(
        "hermes_cli.gateway_runtime_progress:StartRunway.extend",
        start_runway_extend
    ),
];
