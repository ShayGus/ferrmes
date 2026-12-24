//! `hermes_cli.observability.shared_metrics_install_run` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_install_run:pending_installs_dir`
fn pending_installs_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &op(world, Op::Div, &home, &text("telemetry")).await?,
                &text("shared_metrics"),
            )
            .await?,
            &world
                .look_up("hermes_cli.observability.shared_metrics_install_run:PENDING_DIRNAME")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:purge_pending_installs`
fn purge_pending_installs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        call(
            world,
            "shutil:rmtree",
            Args::new([call(
                world,
                "hermes_cli.observability.shared_metrics_install_run:pending_installs_dir",
                Args::new([home.clone()]),
            )
            .await?])
            .with("ignore_errors", Val::Bool(true)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:_epoch`
fn epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:int")?)
                .await?
                && !(world
                    .is_instance(&value, &world.name("builtins:bool")?)
                    .await?)
                && (ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:install_run_fields`
fn install_run_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let contract = world
            .look_up("hermes_cli.observability.shared_metrics_contract")
            .await?;
        if !(world
            .is_instance(&receipt, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:set", Args::new([receipt.clone()])).await?,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_install_run:_RECEIPT_KEYS")
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if !(world.is_instance(&item(world, &receipt, &text("id")).await?, &world.name("builtins:str")?).await?) || !(world.is_true(&world.call(&world.look_up("hermes_cli.observability.shared_metrics_install_run:_RECEIPT_ID").await?, "fullmatch", Args::new([item(world, &receipt, &text("id")).await?])).await?).await?) {
return Ok(Val::None);
}
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_install_run:_epoch",
                    Args::new([item(world, &receipt, &text("started_at")).await?]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_install_run:_epoch",
                    Args::new([item(world, &receipt, &text("finished_at")).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let started = part_1;
        let finished = part_2;
        if started.is_none()
            || finished.is_none()
            || (ordered(world, &finished, &started, std::cmp::Ordering::is_lt).await?)
        {
            return Ok(Val::None);
        }
        let fields = {
            let new_3 = NewDict::default();
            new_3.put(
                text("duration_bucket"),
                world
                    .call(
                        &contract,
                        "update_duration_bucket",
                        Args::new([op(
                            world,
                            Op::Mul,
                            &op(world, Op::Sub, &finished, &started).await?,
                            &Val::Int(1000),
                        )
                        .await?]),
                    )
                    .await?,
            );
            new_3.put(
                text("failed_stage"),
                item(world, &receipt, &text("failed_stage")).await?,
            );
            new_3.put(
                text("failure_class"),
                item(world, &receipt, &text("failure_class")).await?,
            );
            new_3.put(
                text("installer"),
                item(world, &receipt, &text("installer")).await?,
            );
            new_3.put(
                text("outcome"),
                item(world, &receipt, &text("outcome")).await?,
            );
            new_3.done()
        };
        if !(world
            .is_true(
                &world
                    .call(
                        &contract,
                        "counter_dimensions_are_valid",
                        Args::new([
                            world.get(&contract, "INSTALL_RUN_METRIC").await?,
                            fields.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let succeeded = Val::Bool(
            equal(
                world,
                &item(world, &fields, &text("outcome")).await?,
                &text("success"),
            )
            .await?,
        );
        if (!equal(
            world,
            &succeeded,
            &Val::Bool(
                equal(
                    world,
                    &item(world, &fields, &text("failed_stage")).await?,
                    &text("none"),
                )
                .await?,
            ),
        )
        .await?)
            || (!equal(
                world,
                &succeeded,
                &Val::Bool(
                    equal(
                        world,
                        &item(world, &fields, &text("failure_class")).await?,
                        &text("none"),
                    )
                    .await?,
                ),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(fields.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:_recorded_latch`
fn recorded_latch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let receipt_id = locals.take("receipt_id");
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &op(world, Op::Div, &home, &text("telemetry")).await?,
                    &text("shared_metrics"),
                )
                .await?,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_install_run:RECORDED_DIRNAME")
                    .await?,
            )
            .await?,
            &receipt_id,
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:_mark_recorded`
fn mark_recorded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let latch = locals.take("latch");
        let mut done_1 = block(async {
world.call(&world.get(&latch, "parent").await?, "mkdir", Args::default().with("parents", Val::Bool(true)).with("exist_ok", Val::Bool(true))).await?;
world.call(&latch, "touch", Args::default()).await?;
let mut each_2 = Each::of(world, &item(world, &call(world, "builtins:sorted", Args::new([world.call(&world.get(&latch, "parent").await?, "iterdir", Args::default()).await?]).with("key", world.closure("hermes_cli.observability.shared_metrics_install_run:_mark_recorded.<locals>.<lambda>", &[], mark_recorded_lambda, vec![Param { name: "p", kind: "", default: None }], &[])).with("reverse", Val::Bool(true))).await?, &slice(world, world.look_up("hermes_cli.observability.shared_metrics_install_run:_RECORDED_KEEP").await?, Val::None, Val::None).await?).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let stale = thing_3;
world.call(&stale, "unlink", Args::default().with("missing_ok", Val::Bool(true))).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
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

/// `hermes_cli.observability.shared_metrics_install_run:_mark_recorded.<locals>.<lambda>`
fn mark_recorded_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        Ok(world
            .get(&world.call(&p, "stat", Args::default()).await?, "st_mtime")
            .await?)
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:_today_start`
fn today_start(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let isoformat = world
            .look_up("hermes_cli.observability.shared_metrics.store:_isoformat")
            .await?;
        let utc_now = world
            .look_up("hermes_cli.observability.shared_metrics.store:_utc_now")
            .await?;
        world.call(&isoformat, "__call__", Args::new([world.call(&world.look_up("hermes_cli.observability.shared_metrics_install_run:datetime").await?, "combine", Args::new([world.call(&world.call(&utc_now, "__call__", Args::default()).await?, "date", Args::default()).await?, world.call(&world.get(&world.look_up("hermes_cli.observability.shared_metrics_install_run:datetime").await?, "min").await?, "time", Args::default()).await?]).with("tzinfo", world.look_up("hermes_cli.observability.shared_metrics_install_run:UTC").await?)).await?])).await
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:consented_day`
fn consented_day(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let read_raw_config_readonly = world
            .look_up("hermes_cli.config:read_raw_config_readonly")
            .await?;
        let resolve_send_config = world
            .look_up("hermes_cli.observability.shared_metrics_send_config:resolve_send_config")
            .await?;
        let send = world
            .call(
                &resolve_send_config,
                "__call__",
                Args::new([{
                    let first_1 = world
                        .call(&read_raw_config_readonly, "__call__", Args::default())
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                }]),
            )
            .await?;
        if !(world.is_true(&world.get(&send, "enabled").await?).await?) {
            return Ok(Val::Bool(false));
        }
        if !(world.is_true(&world.get(&send, "send").await?).await?) {
            return Ok(Val::Bool(true));
        }
        let sharedmetricsstore = world
            .look_up("hermes_cli.observability.shared_metrics:SharedMetricsStore")
            .await?;
        let root = op(
            world,
            Op::Div,
            &op(world, Op::Div, &home, &text("telemetry")).await?,
            &text("shared_metrics"),
        )
        .await?;
        let mut row = Val::None;
        let mut done_2 = block(async {
let scope_3 = world.call(&world.call(&sharedmetricsstore, "__call__", Args::new([op(world, Op::Div, &root, &text("metrics.sqlite3")).await?, op(world, Op::Div, &root, &text("outbox")).await?])).await?, "_connection", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let connection = entered_5;
row = world.call(&world.call(&connection, "execute", Args::new([text("SELECT 1 FROM send_consent_windows WHERE closed_at IS NULL AND opened_at <= ? LIMIT 1"), Val::tuple([call(world, "hermes_cli.observability.shared_metrics_install_run:_today_start", Args::default()).await?])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.look_up("sqlite3:Error").await?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(!row.is_none()))
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:_claim_receipt`
fn claim_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let reporting = world
            .look_up("hermes_cli.observability.shared_metrics_process:_REPORTING")
            .await?;
        let claimer_alive = world
            .look_up("hermes_cli.observability.shared_metrics_process:_claimer_alive")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&path, "name").await?,
                        "endswith",
                        Args::new([reporting.clone()]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&claimer_alive, "__call__", Args::new([path.clone()]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let claimed = world
            .call(
                &path,
                "with_name",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &item(
                            world,
                            &world
                                .call(
                                    &world.get(&path, "name").await?,
                                    "split",
                                    Args::new([text(".json")]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(".json.");
                    shown_1 += &shown(
                        world,
                        &call(world, "os:getpid", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1 += &shown(world, &reporting, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        let mut done_2 = block(async {
            call(
                world,
                "os:replace",
                Args::new([path.clone(), claimed.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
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
        Ok(claimed.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:_stale`
fn stale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let utc_now = world
            .look_up("hermes_cli.observability.shared_metrics.store:_utc_now")
            .await?;
        Ok(Val::Bool(ordered(world, &op(world, Op::Sub, &world.call(&world.call(&utc_now, "__call__", Args::default()).await?, "timestamp", Args::default()).await?, &item(world, &receipt, &text("finished_at")).await?).await?, &world.look_up("hermes_cli.observability.shared_metrics_install_run:MAX_RECEIPT_AGE_SECONDS").await?, std::cmp::Ordering::is_gt).await?))
    })
}

/// `hermes_cli.observability.shared_metrics_install_run:report_pending_installs`
fn report_pending_installs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut done_1 = block(async {
            let relay_runtime = world.look_up("agent.relay_runtime").await?;
            let contract = world
                .look_up("hermes_cli.observability.shared_metrics_contract")
                .await?;
            let emit_saved = world
                .look_up("hermes_cli.observability.shared_metrics_events:emit_saved")
                .await?;
            let settle_claim = world
                .look_up("hermes_cli.observability.shared_metrics_process:settle_claim")
                .await?;
            let directory = call(
                world,
                "hermes_cli.observability.shared_metrics_install_run:pending_installs_dir",
                Args::new([home.clone()]),
            )
            .await?;
            if !(world
                .is_true(&world.call(&directory, "is_dir", Args::default()).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &relay_runtime,
                            "relay_instrumentation_enabled",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let reportable = call(
                world,
                "hermes_cli.observability.shared_metrics_install_run:consented_day",
                Args::new([home.clone()]),
            )
            .await?;
            let mut receipt = Val::None;
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.call(&directory, "iterdir", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let path = thing_3;
                if world
                    .is_true(
                        &world
                            .call(
                                &world.get(&path, "name").await?,
                                "startswith",
                                Args::new([text(".")]),
                            )
                            .await?,
                    )
                    .await?
                    || (!contains(world, &world.get(&path, "name").await?, &text(".json")).await?)
                {
                    continue;
                }
                let claimed = call(
                    world,
                    "hermes_cli.observability.shared_metrics_install_run:_claim_receipt",
                    Args::new([path.clone()]),
                )
                .await?;
                if claimed.is_none() {
                    continue;
                }
                let mut done_4 = block(async {
                    receipt = call(
                        world,
                        "json:loads",
                        Args::new([world
                            .call(
                                &claimed,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(
                        world,
                        &error_5,
                        &Val::tuple([
                            world.name("builtins:OSError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        done_4 = block(async {
                            receipt = Val::None;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                let fields = call(
                    world,
                    "hermes_cli.observability.shared_metrics_install_run:install_run_fields",
                    Args::new([receipt.clone()]),
                )
                .await?;
                if fields.is_none()
                    || !(world
                        .is_instance(&receipt, &world.name("builtins:dict")?)
                        .await?)
                    || world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.observability.shared_metrics_install_run:_stale",
                                Args::new([receipt.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &settle_claim,
                            "__call__",
                            Args::new([claimed.clone(), path.clone(), Val::Bool(true)]),
                        )
                        .await?;
                    continue;
                }
                let latch = call(
                    world,
                    "hermes_cli.observability.shared_metrics_install_run:_recorded_latch",
                    Args::new([home.clone(), item(world, &receipt, &text("id")).await?]),
                )
                .await?;
                if world
                    .is_true(&world.call(&latch, "exists", Args::default()).await?)
                    .await?
                {
                    world
                        .call(
                            &settle_claim,
                            "__call__",
                            Args::new([claimed.clone(), path.clone(), Val::Bool(true)]),
                        )
                        .await?;
                    continue;
                }
                if !world.is_true(&reportable).await? {
                    world
                        .call(
                            &settle_claim,
                            "__call__",
                            Args::new([claimed.clone(), path.clone(), Val::Bool(false)]),
                        )
                        .await?;
                    continue;
                }
                let saved = Val::Bool(
                    equal(
                        world,
                        &world
                            .call(
                                &emit_saved,
                                "__call__",
                                Args::new([list(vec![Val::tuple([
                                    world.get(&contract, "INSTALL_RUN_MARK").await?,
                                    fields.clone(),
                                ])])]),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                );
                if world.is_true(&saved).await? {
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_install_run:_mark_recorded",
                        Args::new([latch.clone()]),
                    )
                    .await?;
                }
                world
                    .call(
                        &settle_claim,
                        "__call__",
                        Args::new([claimed.clone(), path.clone(), saved.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up(
                                    "hermes_cli.observability.shared_metrics_install_run:logger",
                                )
                                .await?,
                            "debug",
                            Args::new([text("Pending install receipts not reported")])
                                .with("exc_info", error_6.clone()),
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

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_install_run:pending_installs_dir",
        pending_installs_dir
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:purge_pending_installs",
        purge_pending_installs
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:_epoch",
        epoch
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:install_run_fields",
        install_run_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:_recorded_latch",
        recorded_latch
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:_mark_recorded",
        mark_recorded
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:_today_start",
        today_start
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:consented_day",
        consented_day
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:_claim_receipt",
        claim_receipt
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:_stale",
        stale
    ),
    code!(
        "hermes_cli.observability.shared_metrics_install_run:report_pending_installs",
        report_pending_installs
    ),
];
