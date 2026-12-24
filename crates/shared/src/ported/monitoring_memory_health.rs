//! `agent.monitoring.memory_health` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.monitoring.memory_health:<lambda>:25`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(&s, "get", Args::new([text("last_boot_oom_kill")]))
                    .await?,
                &text("cgroup"),
            )
            .await?,
        ))
    })
}

/// `agent.monitoring.memory_health:<lambda>:26`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(matches!(
            world
                .call(&s, "get", Args::new([text("last_boot_memory_starved")]))
                .await?,
            Val::Bool(true)
        )))
    })
}

/// `agent.monitoring.memory_health:<lambda>:27`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(matches!(
            world
                .call(&s, "get", Args::new([text("last_boot_watchdog_exit")]))
                .await?,
            Val::Bool(true)
        )))
    })
}

/// `agent.monitoring.memory_health:<lambda>:28`
fn lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(&s, "get", Args::new([text("last_boot_oom_kill")]))
                    .await?,
                &text("host"),
            )
            .await?,
        ))
    })
}

/// `agent.monitoring.memory_health:<lambda>:29`
fn lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(matches!(
            world
                .call(&s, "get", Args::new([text("last_boot_suspected_oom")]))
                .await?,
            Val::Bool(true)
        )))
    })
}

/// `agent.monitoring.memory_health:<lambda>:30`
fn lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(matches!(
            world
                .call(&s, "get", Args::new([text("last_boot_unclean")]))
                .await?,
            Val::Bool(true)
        )))
    })
}

/// `agent.monitoring.memory_health:previous_exit_class`
fn previous_exit_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let status = locals.take("status");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.monitoring.memory_health:_PREVIOUS_EXIT_PRECEDENCE")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let label = part_3;
            let matches = part_4;
            if world
                .is_true(
                    &world
                        .call(&matches, "__call__", Args::new([status.clone()]))
                        .await?,
                )
                .await?
            {
                return Ok(label.clone());
            }
        }
        Ok(
            if world
                .is_true(
                    &world
                        .call(&status, "get", Args::new([text("boot_id")]))
                        .await?,
                )
                .await?
            {
                text("none")
            } else {
                text("unknown")
            },
        )
    })
}

/// `agent.monitoring.memory_health:_memory_status`
fn memory_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "agent.monitoring.memory_health:get_lifecycle_sentinel_path",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?,
                call(world, "time:monotonic", Args::default()).await?,
            ]),
        )
        .await?;
        let key = part_1;
        let now = part_2;
        let scope_3 = world
            .look_up("agent.monitoring.memory_health:_status_lock")
            .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            if (equal(
                world,
                &world
                    .call(
                        &world
                            .look_up("agent.monitoring.memory_health:_status_memo")
                            .await?,
                        "get",
                        Args::new([text("key")]),
                    )
                    .await?,
                &key,
            )
            .await?)
                && ('compare: {
                    let side_7 = Val::Int(0);
                    let side_5 = op(
                        world,
                        Op::Sub,
                        &now,
                        &item(
                            world,
                            &world
                                .look_up("agent.monitoring.memory_health:_status_memo")
                                .await?,
                            &text("at"),
                        )
                        .await?,
                    )
                    .await?;
                    if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_6 = world
                        .look_up("agent.monitoring.memory_health:_STATUS_TTL_S")
                        .await?;
                    if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    true
                })
            {
                return Ok(Flow::Return(
                    item(
                        world,
                        &world
                            .look_up("agent.monitoring.memory_health:_status_memo")
                            .await?,
                        &text("status"),
                    )
                    .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let status = call(
            world,
            "agent.monitoring.memory_health:collect_memory_status",
            Args::default(),
        )
        .await?;
        let scope_8 = world
            .look_up("agent.monitoring.memory_health:_status_lock")
            .await?;
        enter(world, &scope_8).await?;
        let done_9 = block(async {
            world
                .call(
                    &world
                        .look_up("agent.monitoring.memory_health:_status_memo")
                        .await?,
                    "update",
                    Args::default()
                        .with("key", key.clone())
                        .with("at", now.clone())
                        .with("status", status.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_8, done_9).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(status.clone())
    })
}

/// `agent.monitoring.memory_health:build_memory_health_metrics`
fn build_memory_health_metrics(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let status = call(
            world,
            "agent.monitoring.memory_health:_memory_status",
            Args::default(),
        )
        .await?;
        Ok(list(vec![
            call(
                world,
                "agent.monitoring.memory_health:GatewayMetric",
                Args::default()
                    .with(
                        "name",
                        world
                            .look_up("agent.monitoring.memory_health:PREVIOUS_EXIT_METRIC")
                            .await?,
                    )
                    .with("value", Val::Int(1))
                    .with("attributes", {
                        let new_1 = NewDict::default();
                        new_1.all(&base, world).await?;
                        new_1.put(
                            text("hermes.previous_exit"),
                            call(
                                world,
                                "agent.monitoring.memory_health:previous_exit_class",
                                Args::new([status.clone()]),
                            )
                            .await?,
                        );
                        new_1.done()
                    }),
            )
            .await?,
            call(
                world,
                "agent.monitoring.memory_health:GatewayMetric",
                Args::default()
                    .with(
                        "name",
                        world
                            .look_up("agent.monitoring.memory_health:MEMORY_PRESSURE_METRIC")
                            .await?,
                    )
                    .with("value", Val::Int(1))
                    .with("attributes", {
                        let new_2 = NewDict::default();
                        new_2.all(&base, world).await?;
                        new_2.put(
                            text("hermes.memory_pressure"),
                            item(world, &status, &text("pressure")).await?,
                        );
                        new_2.done()
                    }),
            )
            .await?,
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.monitoring.memory_health:<lambda>:25", lambda),
    code!("agent.monitoring.memory_health:<lambda>:26", lambda_2),
    code!("agent.monitoring.memory_health:<lambda>:27", lambda_3),
    code!("agent.monitoring.memory_health:<lambda>:28", lambda_4),
    code!("agent.monitoring.memory_health:<lambda>:29", lambda_5),
    code!("agent.monitoring.memory_health:<lambda>:30", lambda_6),
    code!(
        "agent.monitoring.memory_health:previous_exit_class",
        previous_exit_class
    ),
    code!(
        "agent.monitoring.memory_health:_memory_status",
        memory_status
    ),
    code!(
        "agent.monitoring.memory_health:build_memory_health_metrics",
        build_memory_health_metrics
    ),
];
