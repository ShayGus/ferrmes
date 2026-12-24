//! `hermes_cli.observability.shared_metrics_setup` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_setup:markers_dir`
fn markers_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                .look_up("hermes_cli.observability.shared_metrics_setup:MARKER_DIRNAME")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_setup:_bound`
fn bound(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let mut token = Val::None;
        if world.is_true(&hermes_home).await? {
            let set_hermes_home_override = world
                .look_up("hermes_constants:set_hermes_home_override")
                .await?;
            token = world
                .call(
                    &set_hermes_home_override,
                    "__call__",
                    Args::new([
                        call(world, "builtins:str", Args::new([hermes_home.clone()])).await?,
                    ]),
                )
                .await?;
        }
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            if !token.is_none() {
                let reset_hermes_home_override = world
                    .look_up("hermes_constants:reset_hermes_home_override")
                    .await?;
                world
                    .call(
                        &reset_hermes_home_override,
                        "__call__",
                        Args::new([token.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_setup:provider_setup_fields`
fn provider_setup_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.take("surface");
        let provider = locals.take("provider");
        let mut event = locals.take("event");
        let failure_class = locals.take("failure_class");
        let contract = world
            .look_up("hermes_cli.observability.shared_metrics_contract")
            .await?;
        let provider_metric_name = world
            .look_up("hermes_cli.observability.shared_metrics_catalog:provider_metric_name")
            .await?;
        if (!contains(
            world,
            &world.get(&contract, "PROVIDER_SETUP_SURFACES").await?,
            &surface,
        )
        .await?)
            || (!contains(
                world,
                &world.get(&contract, "PROVIDER_SETUP_EVENTS").await?,
                &event,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut failure = text("none");
        if (equal(world, &event, &text("failed")).await?)
            && (contains(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_setup:_NOT_FAILURES")
                    .await?,
                &failure_class,
            )
            .await?)
        {
            event = text("abandoned");
        } else if equal(world, &event, &text("failed")).await? {
            failure = if contains(
                world,
                &op(
                    world,
                    Op::Sub,
                    &world
                        .get(&contract, "PROVIDER_SETUP_FAILURE_CLASSES")
                        .await?,
                    &set(world, vec![text("none")]).await?,
                )
                .await?,
                &failure_class,
            )
            .await?
            {
                failure_class.clone()
            } else {
                text("other")
            };
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("event"), event.clone());
            new_1.put(text("failure_class"), failure.clone());
            new_1.put(
                text("provider"),
                world
                    .call(
                        &provider_metric_name,
                        "__call__",
                        Args::new([provider.clone()]),
                    )
                    .await?,
            );
            new_1.put(text("surface"), surface.clone());
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics_setup:_save_row`
fn save_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = locals.take("fields");
        if fields.is_none() {
            return Ok(Val::Bool(true));
        }
        let provider_setup_mark = world
            .look_up("hermes_cli.observability.shared_metrics_contract:PROVIDER_SETUP_MARK")
            .await?;
        let emit_saved = world
            .look_up("hermes_cli.observability.shared_metrics_events:emit_saved")
            .await?;
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &emit_saved,
                        "__call__",
                        Args::new([list(vec![Val::tuple([
                            provider_setup_mark.clone(),
                            fields.clone(),
                        ])])]),
                    )
                    .await?,
                &Val::Int(1),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.observability.shared_metrics_setup:begin_provider_setup`
fn begin_provider_setup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.take("surface");
        let provider = locals.take("provider");
        let hermes_home = locals.take("hermes_home");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "hermes_cli.observability.shared_metrics_setup:_bound",
                Args::new([hermes_home.clone()]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let enabled = world
                    .look_up("hermes_cli.observability.relay_shared_metrics:enabled")
                    .await?;
                if !world.is_true(&provider).await?
                    || (contains(
                        world,
                        &world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_setup:_NOT_A_PROVIDER",
                            )
                            .await?,
                        &provider,
                    )
                    .await?)
                    || !(world
                        .is_true(&world.call(&enabled, "__call__", Args::default()).await?)
                        .await?)
                {
                    return Ok(Flow::Return(Val::None));
                }
                let fields = call(
                    world,
                    "hermes_cli.observability.shared_metrics_setup:provider_setup_fields",
                    Args::default()
                        .with("surface", surface.clone())
                        .with("provider", provider.clone())
                        .with("event", text("started")),
                )
                .await?;
                if fields.is_none() {
                    return Ok(Flow::Return(Val::None));
                }
                let get_process_start_time = world
                    .look_up("gateway.status:get_process_start_time")
                    .await?;
                let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
                let home = world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?;
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_setup:report_abandoned_setups",
                    Args::new([home.clone()]),
                )
                .await?;
                let directory = call(
                    world,
                    "hermes_cli.observability.shared_metrics_setup:markers_dir",
                    Args::new([home.clone()]),
                )
                .await?;
                world
                    .call(
                        &directory,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
                let pid = call(world, "os:getpid", Args::default()).await?;
                let marker = op(world, Op::Div, &directory, &{
                    let mut shown_4 = String::new();
                    shown_4 += &shown(world, &surface, ' ', "").await?;
                    shown_4.push_str("-");
                    shown_4 += &shown(world, &pid, ' ', "").await?;
                    shown_4.push_str("-");
                    shown_4 += &shown(
                        world,
                        &call(world, "time:time_ns", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str(".json");
                    Val::from(shown_4)
                })
                .await?;
                let record = {
                    let new_5 = NewDict::default();
                    new_5.put(text("pid"), pid.clone());
                    new_5.put(
                        text("start_time"),
                        world
                            .call(
                                &get_process_start_time,
                                "__call__",
                                Args::new([pid.clone()]),
                            )
                            .await?,
                    );
                    new_5.put(
                        text("started_at"),
                        call(world, "time:time", Args::default()).await?,
                    );
                    new_5.put(text("surface"), surface.clone());
                    new_5.put(
                        text("provider"),
                        item(world, &fields, &text("provider")).await?,
                    );
                    new_5.done()
                };
                let tmp = world
                    .call(
                        &marker,
                        "with_name",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str(".");
                            shown_6 +=
                                &shown(world, &world.get(&marker, "name").await?, ' ', "").await?;
                            shown_6.push_str(".tmp");
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &tmp,
                        "write_text",
                        Args::new([call(world, "json:dumps", Args::new([record.clone()])).await?])
                            .with("encoding", text("utf-8")),
                    )
                    .await?;
                call(
                    world,
                    "os:replace",
                    Args::new([tmp.clone(), marker.clone()]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_setup:_save_row",
                    Args::new([fields.clone()]),
                )
                .await?;
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_setup:SetupFlow",
                        Args::default()
                            .with(
                                "home",
                                call(world, "builtins:str", Args::new([home.clone()])).await?,
                            )
                            .with("surface", surface.clone())
                            .with("provider", item(world, &fields, &text("provider")).await?)
                            .with("marker", marker.clone()),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_setup:logger")
                                .await?,
                            "debug",
                            Args::new([text("Provider setup start not recorded")])
                                .with("exc_info", error_7.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_setup:finish_provider_setup`
fn finish_provider_setup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let flow = locals.take("flow");
        let event = locals.take("event");
        let failure_class = locals.take("failure_class");
        if flow.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let settle_claim = world
                .look_up("hermes_cli.observability.shared_metrics_process:settle_claim")
                .await?;
            let claimed = world
                .call(
                    &world.get(&flow, "marker").await?,
                    "with_name",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 +=
                            &shown(world, &world.get(&flow, "marker.name").await?, ' ', "").await?;
                        shown_2.push_str(".");
                        shown_2 += &shown(
                            world,
                            &call(world, "os:getpid", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(".reporting");
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            let mut done_3 = block(async {
                call(
                    world,
                    "os:replace",
                    Args::new([world.get(&flow, "marker").await?, claimed.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_3? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            let scope_5 = call(
                world,
                "hermes_cli.observability.shared_metrics_setup:_bound",
                Args::new([world.get(&flow, "home").await?]),
            )
            .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                let fields = call(
                    world,
                    "hermes_cli.observability.shared_metrics_setup:provider_setup_fields",
                    Args::default()
                        .with("surface", world.get(&flow, "surface").await?)
                        .with("provider", world.get(&flow, "provider").await?)
                        .with("event", event.clone())
                        .with("failure_class", failure_class.clone()),
                )
                .await?;
                world
                    .call(
                        &settle_claim,
                        "__call__",
                        Args::new([
                            claimed.clone(),
                            world.get(&flow, "marker").await?,
                            call(
                                world,
                                "hermes_cli.observability.shared_metrics_setup:_save_row",
                                Args::new([fields.clone()]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_5, done_6).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_setup:logger")
                                .await?,
                            "debug",
                            Args::new([text("Provider setup end not recorded")])
                                .with("exc_info", error_7.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_setup:_reportable`
fn reportable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let runtime_status_pid_is_live = world
            .look_up("gateway.status:runtime_status_pid_is_live")
            .await?;
        let non_negative_number = world
            .look_up("hermes_cli.observability.shared_metrics_contract:_non_negative_number")
            .await?;
        if !(world
            .is_instance(&record, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let started = world
            .call(
                &non_negative_number,
                "__call__",
                Args::new([world
                    .call(&record, "get", Args::new([text("started_at")]))
                    .await?]),
            )
            .await?;
        if started.is_none()
            || (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "time:time", Args::default()).await?,
                    &started,
                )
                .await?,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_setup:STALE_AFTER_S")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(
                            &runtime_status_pid_is_live,
                            "__call__",
                            Args::new([record.clone()]),
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.observability.shared_metrics_setup:report_abandoned_setups`
fn report_abandoned_setups(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let claimer_alive = world
            .look_up("hermes_cli.observability.shared_metrics_process:_claimer_alive")
            .await?;
        let settle_claim = world
            .look_up("hermes_cli.observability.shared_metrics_process:settle_claim")
            .await?;
        let directory = call(
            world,
            "hermes_cli.observability.shared_metrics_setup:markers_dir",
            Args::new([home.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&directory, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut record = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.call(&directory, "iterdir", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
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
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&path, "name").await?,
                            "endswith",
                            Args::new([text(".reporting")]),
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
                continue;
            }
            let mut done_3 = block(async {
                record = call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &path,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        record = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_3?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&path, "name").await?,
                            "endswith",
                            Args::new([text(".reporting")]),
                        )
                        .await?,
                )
                .await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.observability.shared_metrics_setup:_reportable",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                continue;
            }
            let original = world
                .call(
                    &path,
                    "with_name",
                    Args::new([op(
                        world,
                        Op::Add,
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
                        &text(".json"),
                    )
                    .await?]),
                )
                .await?;
            let claimed = world
                .call(
                    &original,
                    "with_name",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5 +=
                            &shown(world, &world.get(&original, "name").await?, ' ', "").await?;
                        shown_5.push_str(".");
                        shown_5 += &shown(
                            world,
                            &call(world, "os:getpid", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str(".reporting");
                        Val::from(shown_5)
                    }]),
                )
                .await?;
            let mut done_6 = block(async {
                call(
                    world,
                    "os:replace",
                    Args::new([path.clone(), claimed.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                    done_6 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            let fields = if world
                .is_instance(&record, &world.name("builtins:dict")?)
                .await?
            {
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_setup:provider_setup_fields",
                    Args::default()
                        .with(
                            "surface",
                            world
                                .call(&record, "get", Args::new([text("surface")]))
                                .await?,
                        )
                        .with(
                            "provider",
                            world
                                .call(&record, "get", Args::new([text("provider")]))
                                .await?,
                        )
                        .with("event", text("abandoned")),
                )
                .await?
            } else {
                Val::None
            };
            world
                .call(
                    &settle_claim,
                    "__call__",
                    Args::new([
                        claimed.clone(),
                        original.clone(),
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics_setup:_save_row",
                            Args::new([fields.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_setup:record_provider_setup_done`
fn record_provider_setup_done(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.shared("surface");
        let provider = locals.shared("provider");
        let hermes_home = locals.take("hermes_home");
        let background = locals.take("background");
        let mut done_1 = block(async {
let home = Shared::of(Val::None);
let scope_2 = call(world, "hermes_cli.observability.shared_metrics_setup:_bound", Args::new([hermes_home.clone()])).await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
let enabled = world.look_up("hermes_cli.observability.relay_shared_metrics:enabled").await?;
if !world.is_true(&provider.get()).await? || !(world.is_true(&world.call(&enabled, "__call__", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::None));
}
let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
home.set(call(world, "builtins:str", Args::new([world.call(&get_hermes_home, "__call__", Args::default()).await?])).await?);
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
let run = world.closure("hermes_cli.observability.shared_metrics_setup:record_provider_setup_done.<locals>.run", &[], record_provider_setup_done_run, vec![], &[("home", &home), ("provider", &provider), ("surface", &surface)]);
if world.is_true(&background).await? {
world.call(&call(world, "threading:Thread", Args::default().with("target", run.clone()).with("name", text("hermes-setup-metrics")).with("daemon", Val::Bool(true))).await?, "start", Args::default()).await?;
}
else {
world.call(&run, "__call__", Args::default()).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_setup:logger")
                                .await?,
                            "debug",
                            Args::new([text("Provider setup not recorded")])
                                .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_setup:record_provider_setup_done.<locals>.run`
fn record_provider_setup_done_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        let provider = locals.shared("provider");
        let surface = locals.shared("surface");
        call(
            world,
            "hermes_cli.observability.shared_metrics_setup:finish_provider_setup",
            Args::new([
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_setup:begin_provider_setup",
                    Args::new([surface.get(), provider.get()]).with("hermes_home", home.get()),
                )
                .await?,
                text("completed"),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_setup:web_setup_surface`
fn web_setup_surface(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let is_desktop_owned_backend = world
            .look_up("hermes_cli.process_identity:is_desktop_owned_backend")
            .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(&is_desktop_owned_backend, "__call__", Args::default())
                        .await?,
                )
                .await?
            {
                text("desktop")
            } else {
                text("dashboard")
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_setup:markers_dir",
        markers_dir
    ),
    code!(
        "hermes_cli.observability.shared_metrics_setup:_bound",
        bound
    ),
    code!(
        "hermes_cli.observability.shared_metrics_setup:provider_setup_fields",
        provider_setup_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_setup:_save_row",
        save_row
    ),
    code!(
        "hermes_cli.observability.shared_metrics_setup:begin_provider_setup",
        begin_provider_setup
    ),
    code!(
        "hermes_cli.observability.shared_metrics_setup:finish_provider_setup",
        finish_provider_setup
    ),
    code!(
        "hermes_cli.observability.shared_metrics_setup:_reportable",
        reportable
    ),
    code!(
        "hermes_cli.observability.shared_metrics_setup:report_abandoned_setups",
        report_abandoned_setups
    ),
    code!(
        "hermes_cli.observability.shared_metrics_setup:record_provider_setup_done",
        record_provider_setup_done
    ),
    code!(
        "hermes_cli.observability.shared_metrics_setup:web_setup_surface",
        web_setup_surface
    ),
];
