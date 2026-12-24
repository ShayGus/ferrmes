//! `agent.monitoring.cron_health` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.monitoring.cron_health:<lambda>:49`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .look_up("agent.monitoring.cron_health:_AUTH_RE")
                        .await?,
                    "search",
                    Args::new([s.clone()]),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `agent.monitoring.cron_health:classify_cron_error`
fn classify_cron_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let text_ = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = raw.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok({
            let mut found_2 = None;
            let mut each_4 = Each::of(
                world,
                &world
                    .look_up("agent.monitoring.cron_health:_CRON_ERROR_RULES")
                    .await?,
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let match_ = part_6;
                let label = part_7;
                if !(world
                    .is_true(
                        &world
                            .call(&match_, "__call__", Args::new([text_.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_2 = Some(label.clone());
                break 'search_3;
            }
            match found_2 {
                Some(found_2) => found_2,
                None => text("unknown"),
            }
        })
    })
}

/// `agent.monitoring.cron_health:_parse_time`
fn parse_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut done_1 = block(async {
            return Ok(Flow::Return(if world.is_true(&raw).await? {
                world
                    .call(
                        &world
                            .look_up("agent.monitoring.cron_health:datetime")
                            .await?,
                        "fromisoformat",
                        Args::new([call(world, "builtins:str", Args::new([raw.clone()])).await?]),
                    )
                    .await?
            } else {
                Val::None
            }));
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
        Ok(Val::None)
    })
}

/// `agent.monitoring.cron_health:_duration_ms`
fn duration_ms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let start = {
            let first_1 = call(
                world,
                "agent.monitoring.cron_health:_parse_time",
                Args::new([world
                    .call(&record, "get", Args::new([text("started_at")]))
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "agent.monitoring.cron_health:_parse_time",
                    Args::new([world
                        .call(&record, "get", Args::new([text("claimed_at")]))
                        .await?]),
                )
                .await?
            }
        };
        let finish = call(
            world,
            "agent.monitoring.cron_health:_parse_time",
            Args::new([world
                .call(&record, "get", Args::new([text("finished_at")]))
                .await?]),
        )
        .await?;
        if start.is_none() || finish.is_none() {
            return Ok(Val::None);
        }
        let mut duration = Val::None;
        let mut done_2 = block(async {
            duration = call(
                world,
                "builtins:int",
                Args::new([op(
                    world,
                    Op::Mul,
                    &world
                        .call(
                            &op(world, Op::Sub, &finish, &start).await?,
                            "total_seconds",
                            Args::default(),
                        )
                        .await?,
                    &Val::Int(1000),
                )
                .await?]),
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
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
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
        call(
            world,
            "builtins:max",
            Args::new([Val::Int(0), duration.clone()]),
        )
        .await
    })
}

/// `agent.monitoring.cron_health:project_execution_event`
fn project_execution_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let delivery_outcome = locals.take("delivery_outcome");
        let status = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&record, "get", Args::new([text("status")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("unknown")
                        }
                    }]),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let source = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world
                            .call(&record, "get", Args::new([text("source")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("unknown")
                        }
                    }]),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let outcome = if !delivery_outcome.is_none() {
            world
                .call(
                    &call(world, "builtins:str", Args::new([delivery_outcome.clone()])).await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            Val::None
        };
        call(
            world,
            "agent.monitoring.cron_health:CronExecutionEvent",
            Args::default()
                .with(
                    "status",
                    if contains(
                        world,
                        &world
                            .look_up("agent.monitoring.cron_health:_KNOWN_STATUSES")
                            .await?,
                        &status,
                    )
                    .await?
                    {
                        status.clone()
                    } else {
                        text("unknown")
                    },
                )
                .with(
                    "job_key",
                    call(
                        world,
                        "agent.monitoring.cron_health:_job_key",
                        Args::new([world
                            .call(&record, "get", Args::new([text("job_id")]))
                            .await?]),
                    )
                    .await?,
                )
                .with(
                    "source",
                    if (contains(
                        world,
                        &world
                            .look_up("agent.monitoring.cron_health:_KNOWN_SOURCES")
                            .await?,
                        &source,
                    )
                    .await?)
                        || (equal(world, &source, &text("unknown")).await?)
                    {
                        source.clone()
                    } else {
                        text("external")
                    },
                )
                .with(
                    "duration_ms",
                    call(
                        world,
                        "agent.monitoring.cron_health:_duration_ms",
                        Args::new([record.clone()]),
                    )
                    .await?,
                )
                .with(
                    "delivery_outcome",
                    if contains(
                        world,
                        &world
                            .look_up("agent.monitoring.cron_health:_KNOWN_DELIVERY_OUTCOMES")
                            .await?,
                        &outcome,
                    )
                    .await?
                    {
                        outcome.clone()
                    } else {
                        Val::None
                    },
                )
                .with(
                    "error_class",
                    if contains(
                        world,
                        &set(world, vec![text("failed"), text("unknown")]).await?,
                        &status,
                    )
                    .await?
                    {
                        call(
                            world,
                            "agent.monitoring.cron_health:classify_cron_error",
                            Args::new([world
                                .call(&record, "get", Args::new([text("error")]))
                                .await?]),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                ),
        )
        .await
    })
}

/// `agent.monitoring.cron_health:emit_execution_state`
fn emit_execution_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let delivery_outcome = locals.take("delivery_outcome");
        if !world.is_true(&record).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let emitter = world.look_up("agent.monitoring.emitter").await?;
            let event = call(
                world,
                "agent.monitoring.cron_health:project_execution_event",
                Args::new([record.clone()]).with("delivery_outcome", delivery_outcome.clone()),
            )
            .await?;
            let target = world.call(&emitter, "get_emitter", Args::default()).await?;
            world
                .call(&target, "emit", Args::new([event.clone()]))
                .await?;
            if contains(
                world,
                &world
                    .look_up("agent.monitoring.cron_health:_TERMINAL_STATUSES")
                    .await?,
                &world.get(&event, "status").await?,
            )
            .await?
            {
                world
                    .call(
                        &target,
                        "flush",
                        Args::default().with("timeout", Val::Float(1.0)),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.monitoring.cron_health:logger").await?,
                            "debug",
                            Args::new([text("cron execution telemetry emit failed")])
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

/// `agent.monitoring.cron_health:_is_overdue`
fn is_overdue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let now = locals.take("now");
        if !(world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("enabled"), Val::Bool(true)]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut next_run = call(
            world,
            "agent.monitoring.cron_health:_parse_time",
            Args::new([world
                .call(&job, "get", Args::new([text("next_run_at")]))
                .await?]),
        )
        .await?;
        let schedule = world
            .call(&job, "get", Args::new([text("schedule")]))
            .await?;
        if next_run.is_none()
            || !(world
                .is_instance(&schedule, &world.name("builtins:dict")?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            if (world.get(&next_run, "tzinfo").await?.is_none())
                && (!world.get(&now, "tzinfo").await?.is_none())
            {
                next_run = world
                    .call(
                        &next_run,
                        "replace",
                        Args::default().with("tzinfo", world.get(&now, "tzinfo").await?),
                    )
                    .await?;
            }
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world
                        .call(
                            &op(world, Op::Sub, &now, &next_run).await?,
                            "total_seconds",
                            Args::default(),
                        )
                        .await?,
                    &call(
                        world,
                        "agent.monitoring.cron_health:_compute_grace_seconds",
                        Args::new([
                            schedule.clone(),
                            world
                                .call(&job, "get", Args::new([text("grace_minutes")]))
                                .await?,
                        ]),
                    )
                    .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            )));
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
        Ok(Val::None)
    })
}

/// `agent.monitoring.cron_health:_job_metrics`
fn job_metrics(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metrics = locals.take("metrics");
        let enabled = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "agent.monitoring.cron_health:load_jobs",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let job = thing_3;
                if !(world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("enabled"), Val::Bool(true)]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(job.clone());
            }
            all_1
        });
        world
            .call(
                &metrics,
                "append",
                Args::new([call(
                    world,
                    "agent.monitoring.cron_health:GatewayMetric",
                    Args::new([
                        text("hermes.cron.jobs.enabled"),
                        call(world, "builtins:len", Args::new([enabled.clone()])).await?,
                        NewDict::default().done(),
                    ]),
                )
                .await?]),
            )
            .await?;
        world
            .call(
                &metrics,
                "append",
                Args::new([call(
                    world,
                    "agent.monitoring.cron_health:GatewayMetric",
                    Args::new([
                        text("hermes.cron.jobs.overdue"),
                        call(
                            world,
                            "builtins:sum",
                            Args::new([list({
                                let mut all_4 = Vec::new();
                                let mut each_5 = Each::of(world, &enabled).await?;
                                while let Some(thing_6) = each_5.next(world).await? {
                                    let job = thing_6;
                                    if !(world
                                        .is_true(
                                            &call(
                                                world,
                                                "agent.monitoring.cron_health:_is_overdue",
                                                Args::new([
                                                    job.clone(),
                                                    call(
                                                        world,
                                                        "agent.monitoring.cron_health:_now",
                                                        Args::default(),
                                                    )
                                                    .await?,
                                                ]),
                                            )
                                            .await?,
                                        )
                                        .await?)
                                    {
                                        continue;
                                    }
                                    all_4.push(Val::Int(1));
                                }
                                all_4
                            })]),
                        )
                        .await?,
                        NewDict::default().done(),
                    ]),
                )
                .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.monitoring.cron_health:_freshness_metric`
fn freshness_metric(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.shared("name");
        let reader = locals.shared("reader");
        let build = world.closure(
            "agent.monitoring.cron_health:_freshness_metric.<locals>.build",
            &[],
            freshness_metric_build,
            vec![Param {
                name: "metrics",
                kind: "",
                default: None,
            }],
            &[("name", &name), ("reader", &reader)],
        );
        Ok(build.clone())
    })
}

/// `agent.monitoring.cron_health:_freshness_metric.<locals>.build`
fn freshness_metric_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metrics = locals.take("metrics");
        let name = locals.shared("name");
        let reader = locals.shared("reader");
        let value = world
            .call(&reader.get(), "__call__", Args::default())
            .await?;
        if !value.is_none() {
            world
                .call(
                    &metrics,
                    "append",
                    Args::new([call(
                        world,
                        "agent.monitoring.cron_health:GatewayMetric",
                        Args::new([
                            name.get(),
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Float(0.0),
                                    call(world, "builtins:float", Args::new([value.clone()]))
                                        .await?,
                                ]),
                            )
                            .await?,
                            NewDict::default().done(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.monitoring.cron_health:_single_metric`
fn single_metric(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.shared("name");
        let reader = locals.shared("reader");
        Ok(world.closure(
            "agent.monitoring.cron_health:_single_metric.<locals>.<lambda>",
            &[],
            single_metric_lambda,
            vec![Param {
                name: "metrics",
                kind: "",
                default: None,
            }],
            &[("name", &name), ("reader", &reader)],
        ))
    })
}

/// `agent.monitoring.cron_health:_single_metric.<locals>.<lambda>`
fn single_metric_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metrics = locals.take("metrics");
        let name = locals.shared("name");
        let reader = locals.shared("reader");
        Ok(world
            .call(
                &metrics,
                "append",
                Args::new([call(
                    world,
                    "agent.monitoring.cron_health:GatewayMetric",
                    Args::new([
                        name.get(),
                        world
                            .call(&reader.get(), "__call__", Args::default())
                            .await?,
                        NewDict::default().done(),
                    ]),
                )
                .await?]),
            )
            .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:154`
fn lambda_2(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "agent.monitoring.cron_health:get_ticker_heartbeat_age",
            Args::default(),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:155`
fn lambda_3(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "agent.monitoring.cron_health:get_ticker_success_age",
            Args::default(),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:156`
fn lambda_4(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "agent.monitoring.cron_health:get_catch_up_occurrence_count",
            Args::default(),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:158`
fn lambda_5(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "builtins:len",
            Args::new([call(
                world,
                "agent.monitoring.cron_health:get_running_job_ids",
                Args::default(),
            )
            .await?]),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:161`
fn lambda_6(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "builtins:int",
            Args::new([Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "agent.monitoring.cron_health:degraded_records",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?),
            )]),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:162`
fn lambda_7(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "agent.monitoring.cron_health:degraded_records",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let r = thing_3;
                    all_1.push(world.get(&r, "skipped_runs").await?);
                }
                all_1
            })]),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:build_cron_health_snapshot`
fn build_cron_health_snapshot(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metrics = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.monitoring.cron_health:_METRIC_GROUPS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let build = part_3;
            let failure_msg = part_4;
            let mut done_5 = block(async {
                world
                    .call(&build, "__call__", Args::new([metrics.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("agent.monitoring.cron_health:logger").await?,
                                "debug",
                                Args::new([failure_msg.clone()]).with("exc_info", error_6.clone()),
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
        call(
            world,
            "agent.monitoring.cron_health:CronHealthSnapshot",
            Args::default()
                .with("metrics", metrics.clone())
                .with("events", list(vec![])),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.monitoring.cron_health:<lambda>:49", lambda),
    code!(
        "agent.monitoring.cron_health:classify_cron_error",
        classify_cron_error
    ),
    code!("agent.monitoring.cron_health:_parse_time", parse_time),
    code!("agent.monitoring.cron_health:_duration_ms", duration_ms),
    code!(
        "agent.monitoring.cron_health:project_execution_event",
        project_execution_event
    ),
    code!(
        "agent.monitoring.cron_health:emit_execution_state",
        emit_execution_state
    ),
    code!("agent.monitoring.cron_health:_is_overdue", is_overdue),
    code!("agent.monitoring.cron_health:_job_metrics", job_metrics),
    code!(
        "agent.monitoring.cron_health:_freshness_metric",
        freshness_metric
    ),
    code!(
        "agent.monitoring.cron_health:_freshness_metric.<locals>.build",
        freshness_metric_build
    ),
    code!("agent.monitoring.cron_health:_single_metric", single_metric),
    code!("agent.monitoring.cron_health:<lambda>:154", lambda_2),
    code!("agent.monitoring.cron_health:<lambda>:155", lambda_3),
    code!("agent.monitoring.cron_health:<lambda>:156", lambda_4),
    code!("agent.monitoring.cron_health:<lambda>:158", lambda_5),
    code!("agent.monitoring.cron_health:<lambda>:161", lambda_6),
    code!("agent.monitoring.cron_health:<lambda>:162", lambda_7),
    code!(
        "agent.monitoring.cron_health:build_cron_health_snapshot",
        build_cron_health_snapshot
    ),
];
