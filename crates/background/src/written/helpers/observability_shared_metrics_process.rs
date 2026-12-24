//! `hermes_cli.observability.shared_metrics_process` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_process:crash_class`
fn crash_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_process:_CRASH_CLASSES")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let kind = part_5;
                let label = part_6;
                if !(world.is_instance(&exc, &kind).await?) {
                    continue;
                }
                found_1 = Some(label.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => text("other"),
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_process:markers_dir`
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
                .look_up("hermes_cli.observability.shared_metrics_process:MARKER_DIRNAME")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_process:_write_marker`
fn write_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let record = locals.take("record");
        let tmp = world
            .call(
                &path,
                "with_name",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str(".");
                    shown_1 += &shown(world, &world.get(&path, "name").await?, ' ', "").await?;
                    shown_1.push_str(".tmp");
                    Val::from(shown_1)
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
        call(world, "os:replace", Args::new([tmp.clone(), path.clone()])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_process:stamp_exit`
fn stamp_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exit_kind = locals.take("exit_kind");
        let crash = locals.take("crash");
        let mut done_1 = block(async {
            let scope_2 = world
                .look_up("hermes_cli.observability.shared_metrics_process:_STATE_LOCK")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let mut record = world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_process:_STATE")
                            .await?,
                        "get",
                        Args::new([text("record")]),
                    )
                    .await?;
                let path = world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_process:_STATE")
                            .await?,
                        "get",
                        Args::new([text("path")]),
                    )
                    .await?;
                if record.is_none()
                    || path.is_none()
                    || (!equal(
                        world,
                        &world
                            .call(&record, "get", Args::new([text("state")]))
                            .await?,
                        &text("running"),
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::None));
                }
                record = {
                    let new_4 = NewDict::default();
                    new_4.all(&record, world).await?;
                    new_4.put(text("state"), exit_kind.clone());
                    new_4.put(text("crash_class"), crash.clone());
                    new_4.done()
                };
                let new_5 = record.clone();
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_process:_STATE")
                        .await?,
                    &text("record"),
                    new_5,
                )
                .await?;
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_process:_write_marker",
                    Args::new([path.clone(), record.clone()]),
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
                                .look_up("hermes_cli.observability.shared_metrics_process:logger")
                                .await?,
                            "debug",
                            Args::new([text("Process exit marker not stamped")])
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

/// `hermes_cli.observability.shared_metrics_process:flush_before_hard_exit`
fn flush_before_hard_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout_s = locals.take("timeout_s");
        let runtimes = Shared::of(
            call(
                world,
                "sys:modules.get",
                Args::new([text("hermes_cli.observability.relay_shared_metrics")]),
            )
            .await?,
        );
        let relay_runtime = Shared::of(
            call(
                world,
                "sys:modules.get",
                Args::new([text("agent.relay_runtime")]),
            )
            .await?,
        );
        let stores = Shared::of(
            call(
                world,
                "sys:modules.get",
                Args::new([text("hermes_cli.observability.shared_metrics")]),
            )
            .await?,
        );
        if runtimes.get().is_none() && relay_runtime.get().is_none() && stores.get().is_none() {
            return Ok(Val::Bool(true));
        }
        let deadline = Shared::of(
            op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &call(
                    world,
                    "builtins:max",
                    Args::new([Val::Float(0.0), timeout_s.clone()]),
                )
                .await?,
            )
            .await?,
        );
        let flush = world.closure("hermes_cli.observability.shared_metrics_process:flush_before_hard_exit.<locals>._flush", &[], flush_before_hard_exit_flush, vec![], &[("deadline", &deadline), ("relay_runtime", &relay_runtime), ("runtimes", &runtimes), ("stores", &stores)]);
        let mut worker = Val::None;
        let mut done_1 = block(async {
            let spawn_context_thread = world
                .look_up("agent.memory_provider:spawn_context_thread")
                .await?;
            worker = world
                .call(
                    &spawn_context_thread,
                    "__call__",
                    Args::new([flush.clone()])
                        .with("name", text("hermes-shared-metrics-exit-flush")),
                )
                .await?;
            world.call(&worker, "start", Args::default()).await?;
            world
                .call(
                    &worker,
                    "join",
                    Args::new([call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Float(0.0),
                            op(
                                world,
                                Op::Sub,
                                &deadline.get(),
                                &call(world, "time:monotonic", Args::default()).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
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
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_process:logger")
                                .await?,
                            "debug",
                            Args::new([text("Shared-metrics exit flush not started")])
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
        if world
            .is_true(&world.call(&worker, "is_alive", Args::default()).await?)
            .await?
        {
            world.call(&world.look_up("hermes_cli.observability.shared_metrics_process:logger").await?, "warning", Args::new([text("Shared-metrics exit flush still running after %.1fs; exiting without it"), timeout_s.clone()])).await?;
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.observability.shared_metrics_process:flush_before_hard_exit.<locals>._flush`
fn flush_before_hard_exit_flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deadline = locals.shared("deadline");
        let relay_runtime = locals.shared("relay_runtime");
        let runtimes = locals.shared("runtimes");
        let stores = locals.shared("stores");
        if !runtimes.get().is_none() {
            world
                .call(&runtimes.get(), "shutdown_runtimes", Args::default())
                .await?;
        }
        if !stores.get().is_none() {
            world
                .call(
                    &stores.get(),
                    "drain_deferring_stores",
                    Args::new([op(
                        world,
                        Op::Sub,
                        &deadline.get(),
                        &world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_process:_DRAIN_MARGIN_S",
                            )
                            .await?,
                    )
                    .await?]),
                )
                .await?;
        }
        let completions = if !relay_runtime.get().is_none() {
            world
                .call(
                    &world.get(&relay_runtime.get(), "HOST_REGISTRY").await?,
                    "shutdown_all",
                    Args::default(),
                )
                .await?
        } else {
            Val::tuple([])
        };
        let mut each_1 = Each::of(world, &completions).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let complete = thing_2;
            world.call(&complete, "wait", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_process:_excepthook`
fn excepthook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let previous = locals.shared("previous");
        let hook = world.closure(
            "hermes_cli.observability.shared_metrics_process:_excepthook.<locals>.hook",
            &[],
            excepthook_hook,
            vec![
                Param {
                    name: "exc_type",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "exc",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "tb",
                    kind: "",
                    default: None,
                },
            ],
            &[("previous", &previous)],
        );
        Ok(hook.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_process:_excepthook.<locals>.hook`
fn excepthook_hook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_type = locals.take("exc_type");
        let exc = locals.take("exc");
        let tb = locals.take("tb");
        let previous = locals.shared("previous");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:issubclass",
                    Args::new([
                        exc_type.clone(),
                        Val::tuple([
                            world.name("builtins:KeyboardInterrupt")?,
                            world.name("builtins:SystemExit")?,
                        ]),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "hermes_cli.observability.shared_metrics_process:stamp_exit",
                Args::new([
                    text("crash"),
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_process:crash_class",
                        Args::new([exc.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        world
            .call(
                &previous.get(),
                "__call__",
                Args::new([exc_type.clone(), exc.clone(), tb.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_process:purge_pending_receipts`
fn purge_pending_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut done_1 = block(async {
            let purge_pending_installs = world
                .look_up(
                    "hermes_cli.observability.shared_metrics_install_run:purge_pending_installs",
                )
                .await?;
            let purge_pending_updates = world
                .look_up("hermes_cli.observability.shared_metrics_update:purge_pending_updates")
                .await?;
            let purge_task_ledgers = world
                .look_up("hermes_cli.observability.shared_metrics.tasks:purge_task_ledgers")
                .await?;
            world
                .call(
                    &purge_pending_updates,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            world
                .call(
                    &purge_pending_installs,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            world
                .call(&purge_task_ledgers, "__call__", Args::new([home.clone()]))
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
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_process:logger")
                                .await?,
                            "debug",
                            Args::new([text("Pending shared-metrics receipts not purged")])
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

/// `hermes_cli.observability.shared_metrics_process:begin_process`
fn begin_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let mut done_1 = block(async {
let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
let onboarding_latch_dirname = world.look_up("hermes_cli.observability.shared_metrics_desktop:ONBOARDING_LATCH_DIRNAME").await?;
let setup_markers_dir = world.look_up("hermes_cli.observability.shared_metrics_setup:markers_dir").await?;
let collection_on = world.look_up("hermes_cli.observability.shared_metrics_update:_collection_on").await?;
if world.is_true(&world.look_up("hermes_cli.observability.shared_metrics_process:_STATE").await?).await? {
return Ok(Flow::Return(Val::None));
}
let new_2 = kind.clone();
put_item(world, &world.look_up("hermes_cli.observability.shared_metrics_process:_STATE").await?, &text("kind"), new_2).await?;
let mut home = Val::None;
let mut directory = Val::None;
if !(world.is_true(&world.call(&collection_on, "__call__", Args::default()).await?).await?) {
home = world.call(&get_hermes_home, "__call__", Args::default()).await?;
call(world, "hermes_cli.observability.shared_metrics_process:purge_pending_receipts", Args::new([home.clone()])).await?;
let latches = op(world, Op::Div, &op(world, Op::Div, &op(world, Op::Div, &home, &text("telemetry")).await?, &text("shared_metrics")).await?, &onboarding_latch_dirname).await?;
let mut each_3 = Each::of(world, &Val::tuple([call(world, "hermes_cli.observability.shared_metrics_process:markers_dir", Args::new([home.clone()])).await?, world.call(&setup_markers_dir, "__call__", Args::new([home.clone()])).await?, latches.clone()])).await?;
while let Some(thing_4) = each_3.next(world).await? {
directory = thing_4;
call(world, "shutil:rmtree", Args::new([directory.clone()]).with("ignore_errors", Val::Bool(true))).await?;
}
return Ok(Flow::Return(Val::None));
}
let get_process_start_time = world.look_up("gateway.status:get_process_start_time").await?;
home = world.call(&get_hermes_home, "__call__", Args::default()).await?;
directory = call(world, "hermes_cli.observability.shared_metrics_process:markers_dir", Args::new([home.clone()])).await?;
world.call(&directory, "mkdir", Args::default().with("parents", Val::Bool(true)).with("exist_ok", Val::Bool(true))).await?;
let pid = call(world, "os:getpid", Args::default()).await?;
let path = op(world, Op::Div, &directory, &{ let mut shown_5 = String::new();
shown_5 += &shown(world, &kind, ' ', "").await?;
shown_5.push_str("-");
shown_5 += &shown(world, &pid, ' ', "").await?;
shown_5.push_str(".json");
Val::from(shown_5) }).await?;
let record = { let new_6 = NewDict::default();
new_6.put(text("kind"), kind.clone());
new_6.put(text("pid"), pid.clone());
new_6.put(text("start_time"), world.call(&get_process_start_time, "__call__", Args::new([pid.clone()])).await?);
new_6.put(text("state"), text("running"));
new_6.done() };
let scope_7 = world.look_up("hermes_cli.observability.shared_metrics_process:_STATE_LOCK").await?;
enter(world, &scope_7).await?;
let done_8 = block(async {
call(world, "hermes_cli.observability.shared_metrics_process:_write_marker", Args::new([path.clone(), record.clone()])).await?;
world.call(&world.look_up("hermes_cli.observability.shared_metrics_process:_STATE").await?, "update", Args::default().with("path", path.clone()).with("record", record.clone())).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_7, done_8).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let new_9 = call(world, "hermes_cli.observability.shared_metrics_process:_excepthook", Args::new([world.look_up("sys:excepthook").await?])).await?;
world.set(&world.look_up("sys").await?, "excepthook", new_9).await?;
call(world, "atexit:register", Args::new([world.look_up("hermes_cli.observability.shared_metrics_process:stamp_exit").await?, text("clean")])).await?;
world.call(&call(world, "threading:Thread", Args::default().with("target", world.look_up("hermes_cli.observability.shared_metrics_process:_report_dead_markers").await?).with("args", Val::tuple([home.clone(), path.clone()])).with("name", text("hermes-exit-metrics")).with("daemon", Val::Bool(true))).await?, "start", Args::default()).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_process:logger")
                                .await?,
                            "debug",
                            Args::new([text("Process exit marker not started")])
                                .with("exc_info", error_10.clone()),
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

/// `hermes_cli.observability.shared_metrics_process:current_process_kind`
fn current_process_kind(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_process:_STATE")
                        .await?,
                    "get",
                    Args::new([text("kind")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("other")
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_process:_claimer_alive`
fn claimer_alive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let runtime_status_pid_is_live = world
            .look_up("gateway.status:runtime_status_pid_is_live")
            .await?;
        let mut claimer = Val::None;
        let mut done_1 = block(async {
            claimer = call(
                world,
                "builtins:int",
                Args::new([item(
                    world,
                    &world
                        .call(
                            &world.get(&path, "name").await?,
                            "rsplit",
                            Args::new([text("."), Val::Int(2)]),
                        )
                        .await?,
                    &Val::Int(-2),
                )
                .await?]),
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
                    world.name("builtins:IndexError")?,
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
        world
            .call(
                &runtime_status_pid_is_live,
                "__call__",
                Args::new([{
                    let new_3 = NewDict::default();
                    new_3.put(text("pid"), claimer.clone());
                    new_3.done()
                }]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics_process:_claim`
fn claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let runtime_status_pid_is_live = world
            .look_up("gateway.status:runtime_status_pid_is_live")
            .await?;
        let mut record_path = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&path, "name").await?,
                        "endswith",
                        Args::new([world
                            .look_up("hermes_cli.observability.shared_metrics_process:_REPORTING")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics_process:_claimer_alive",
                        Args::new([path.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            record_path = path.clone();
        } else {
            record_path = Val::None;
        }
        let mut record = Val::None;
        let mut done_1 = block(async {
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
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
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
        if !(world
            .is_instance(&record, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        if record_path.is_none()
            && (equal(
                world,
                &world
                    .call(&record, "get", Args::new([text("state")]))
                    .await?,
                &text("running"),
            )
            .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &runtime_status_pid_is_live,
                            "__call__",
                            Args::new([record.clone()]),
                        )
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
                    let mut shown_3 = String::new();
                    shown_3 += &shown(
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
                    shown_3.push_str(".json.");
                    shown_3 += &shown(
                        world,
                        &call(world, "os:getpid", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3 += &shown(
                        world,
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_process:_REPORTING")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                }]),
            )
            .await?;
        let mut done_4 = block(async {
            call(
                world,
                "os:replace",
                Args::new([path.clone(), claimed.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(claimed.clone())
    })
}

/// `hermes_cli.observability.shared_metrics_process:process_exit_fields`
fn process_exit_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let crash_classes = world
            .look_up("hermes_cli.observability.shared_metrics_contract:CRASH_CLASSES")
            .await?;
        let process_exit_kinds = world
            .look_up("hermes_cli.observability.shared_metrics_contract:PROCESS_EXIT_KINDS")
            .await?;
        let process_kinds = world
            .look_up("hermes_cli.observability.shared_metrics_contract:PROCESS_KINDS")
            .await?;
        let state = world
            .call(&record, "get", Args::new([text("state")]))
            .await?;
        let exit_kind = if (equal(world, &state, &text("running")).await?)
            || (!contains(world, &process_exit_kinds, &state).await?)
        {
            text("killed")
        } else {
            state.clone()
        };
        let crash = if equal(world, &exit_kind, &text("crash")).await? {
            world
                .call(&record, "get", Args::new([text("crash_class")]))
                .await?
        } else {
            text("none")
        };
        let kind = world
            .call(&record, "get", Args::new([text("kind")]))
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("crash_class"),
                if contains(world, &crash_classes, &crash).await? {
                    crash.clone()
                } else {
                    text("other")
                },
            );
            new_1.put(text("exit_kind"), exit_kind.clone());
            new_1.put(
                text("process_kind"),
                if contains(world, &process_kinds, &kind).await? {
                    kind.clone()
                } else {
                    text("other")
                },
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics_process:settle_claim`
fn settle_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claimed = locals.take("claimed");
        let original = locals.take("original");
        let saved = locals.take("saved");
        let mut done_1 = block(async {
            if world.is_true(&saved).await? {
                world
                    .call(
                        &claimed,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
            } else {
                call(
                    world,
                    "os:replace",
                    Args::new([claimed.clone(), original.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_process:logger")
                                .await?,
                            "debug",
                            Args::new([text("Claimed shared-metrics file not settled")])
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

/// `hermes_cli.observability.shared_metrics_process:_report_dead_markers`
fn report_dead_markers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let own = locals.take("own");
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let contract = world
            .look_up("hermes_cli.observability.shared_metrics_contract")
            .await?;
        let emit_saved = world
            .look_up("hermes_cli.observability.shared_metrics_events:emit_saved")
            .await?;
        let token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([home.clone()]),
            )
            .await?;
        let mut done_1 = block(async {
            let mut record = Val::None;
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "hermes_cli.observability.shared_metrics_process:markers_dir",
                                Args::new([home.clone()]),
                            )
                            .await?,
                            "iterdir",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let path = thing_3;
                if (equal(world, &path, &own).await?)
                    || world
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
                    "hermes_cli.observability.shared_metrics_process:_claim",
                    Args::new([path.clone()]),
                )
                .await?;
                if claimed.is_none() {
                    continue;
                }
                let mut done_4 = block(async {
                    record = call(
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
                            record = Val::None;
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
                let rows = if world
                    .is_instance(&record, &world.name("builtins:dict")?)
                    .await?
                {
                    list(vec![Val::tuple([
                        world.get(&contract, "PROCESS_EXIT_MARK").await?,
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics_process:process_exit_fields",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    ])])
                } else {
                    list(vec![])
                };
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_process:settle_claim",
                    Args::new([
                        claimed.clone(),
                        path.clone(),
                        Val::Bool(
                            equal(
                                world,
                                &world
                                    .call(&emit_saved, "__call__", Args::new([rows.clone()]))
                                    .await?,
                                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                            )
                            .await?,
                        ),
                    ]),
                )
                .await?;
            }
            let report_abandoned_setups = world
                .look_up("hermes_cli.observability.shared_metrics_setup:report_abandoned_setups")
                .await?;
            let report_pending_updates = world
                .look_up("hermes_cli.observability.shared_metrics_update:report_pending_updates")
                .await?;
            world
                .call(&report_pending_updates, "__call__", Args::default())
                .await?;
            world
                .call(
                    &report_abandoned_setups,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            let report_pending_installs = world
                .look_up(
                    "hermes_cli.observability.shared_metrics_install_run:report_pending_installs",
                )
                .await?;
            world
                .call(
                    &report_pending_installs,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            let report_dead_task_ledgers_once = world
                .look_up(
                    "hermes_cli.observability.shared_metrics.tasks:report_dead_task_ledgers_once",
                )
                .await?;
            world
                .call(
                    &report_dead_task_ledgers_once,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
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
                                .look_up("hermes_cli.observability.shared_metrics_process:logger")
                                .await?,
                            "debug",
                            Args::new([text("Dead process markers not reported")])
                                .with("exc_info", error_6.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_7 = block(async {
            world
                .call(
                    &reset_hermes_home_override,
                    "__call__",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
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

/// `hermes_cli.observability.shared_metrics_process:arm_turn`
fn arm_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let mut done_1 = block(async {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            world
                .set(
                    &agent,
                    "_metrics_turn_home",
                    call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(&get_hermes_home, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
                )
                .await?;
            world
                .set(&agent, "_metrics_watchdog_abort_counted", Val::Bool(false))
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
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_process:logger")
                                .await?,
                            "debug",
                            Args::new([text("Turn exit metrics not armed")])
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

/// `hermes_cli.observability.shared_metrics_process:record_watchdog_turn_abort`
fn record_watchdog_turn_abort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let mut done_1 = block(async {
let home = call(world, "builtins:getattr", Args::new([agent.clone(), text("_metrics_turn_home"), Val::None])).await?;
if !world.is_true(&home).await? || world.is_true(&call(world, "builtins:getattr", Args::new([agent.clone(), text("_metrics_watchdog_abort_counted"), Val::Bool(true)])).await?).await? {
return Ok(Flow::Return(Val::None));
}
world.set(&agent, "_metrics_watchdog_abort_counted", Val::Bool(true)).await?;
let reset_hermes_home_override = world.look_up("hermes_constants:reset_hermes_home_override").await?;
let set_hermes_home_override = world.look_up("hermes_constants:set_hermes_home_override").await?;
let contract = world.look_up("hermes_cli.observability.shared_metrics_contract").await?;
let emit = world.look_up("hermes_cli.observability.shared_metrics_events:_emit").await?;
let token = world.call(&set_hermes_home_override, "__call__", Args::new([home.clone()])).await?;
let done_2 = block(async {
world.call(&emit, "__call__", Args::new([world.get(&contract, "PROCESS_EXIT_MARK").await?, world.closure("hermes_cli.observability.shared_metrics_process:record_watchdog_turn_abort.<locals>.<lambda>", &[], record_watchdog_turn_abort_lambda, vec![], &[])])).await?;
Ok(Flow::Next)
}).await;
let end_3 = block(async {
world.call(&reset_hermes_home_override, "__call__", Args::new([token.clone()])).await?;
Ok(Flow::Next)
}).await?;
match end_3 {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
match done_2? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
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
                                .look_up("hermes_cli.observability.shared_metrics_process:logger")
                                .await?,
                            "debug",
                            Args::new([text("Watchdog turn abort not recorded")])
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

/// `hermes_cli.observability.shared_metrics_process:record_watchdog_turn_abort.<locals>.<lambda>`
fn record_watchdog_turn_abort_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("crash_class"), text("none"));
            new_1.put(text("exit_kind"), text("watchdog"));
            new_1.put(
                text("process_kind"),
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_process:current_process_kind",
                    Args::default(),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_process:crash_class",
        crash_class
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:markers_dir",
        markers_dir
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:_write_marker",
        write_marker
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:stamp_exit",
        stamp_exit
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:flush_before_hard_exit",
        flush_before_hard_exit
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:_excepthook",
        excepthook
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:purge_pending_receipts",
        purge_pending_receipts
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:begin_process",
        begin_process
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:current_process_kind",
        current_process_kind
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:_claimer_alive",
        claimer_alive
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:_claim",
        claim
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:process_exit_fields",
        process_exit_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:settle_claim",
        settle_claim
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:_report_dead_markers",
        report_dead_markers
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:arm_turn",
        arm_turn
    ),
    code!(
        "hermes_cli.observability.shared_metrics_process:record_watchdog_turn_abort",
        record_watchdog_turn_abort
    ),
];
