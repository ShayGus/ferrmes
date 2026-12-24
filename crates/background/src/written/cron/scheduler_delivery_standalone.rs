//! `cron.scheduler_delivery_standalone` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_delivery_standalone:_standalone_send`
fn standalone_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.shared("t");
        let content = locals.shared("content");
        let media_files = locals.shared("media_files");
        let send_to_platform = Shared::of(
            world
                .look_up("gateway.outbound.send:_send_to_platform")
                .await?,
        );
        let job = Shared::of(world.get(&t.get(), "job").await?);
        let shutdown_msg = {
            let mut shown_1 = String::new();
            shown_1.push_str("delivery to ");
            shown_1 += &shown(world, &world.get(&t.get(), "where").await?, ' ', "").await?;
            shown_1.push_str(" skipped — interpreter is shutting down");
            Val::from(shown_1)
        };
        let mut base_timeout = Val::None;
        let send_timeout = Shared::of(
            world
                .call(
                    &world
                        .look_up("cron.scheduler_delivery_standalone:_script")
                        .await?,
                    "_media_scaled_timeout",
                    Args::new([
                        {
                            base_timeout = world
                                .call(
                                    &world
                                        .look_up("cron.scheduler_delivery_standalone:_delivery")
                                        .await?,
                                    "_get_standalone_send_timeout",
                                    Args::default(),
                                )
                                .await?;
                            base_timeout.clone()
                        },
                        media_files.get(),
                    ]),
                )
                .await?,
        );
        let send = world.closure(
            "cron.scheduler_delivery_standalone:_standalone_send.<locals>._send",
            &["async"],
            standalone_send_send,
            vec![],
            &[
                ("_send_to_platform", &send_to_platform),
                ("content", &content),
                ("media_files", &media_files),
                ("send_timeout", &send_timeout),
                ("t", &t),
            ],
        );
        let warned = world.closure(
            "cron.scheduler_delivery_standalone:_standalone_send.<locals>._warned",
            &[],
            standalone_send_warned,
            vec![Param {
                name: "msg",
                kind: "",
                default: None,
            }],
            &[("job", &job)],
        );
        let failed = world.closure(
            "cron.scheduler_delivery_standalone:_standalone_send.<locals>._failed",
            &[],
            standalone_send_failed,
            vec![Param {
                name: "e",
                kind: "",
                default: None,
            }],
            &[("job", &job), ("t", &t)],
        );
        let in_flight = world.closure(
            "cron.scheduler_delivery_standalone:_standalone_send.<locals>._in_flight",
            &[],
            standalone_send_in_flight,
            vec![Param {
                name: "seconds",
                kind: "",
                default: None,
            }],
            &[("job", &job), ("t", &t)],
        );
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("cron.scheduler_delivery_standalone:_sched")
                            .await?,
                        "_interpreter_shutting_down",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return world
                .call(&warned, "__call__", Args::new([shutdown_msg.clone()]))
                .await;
        }
        if !(world
            .is_true(&world.call(&content.get(), "strip", Args::default()).await?)
            .await?)
            && !world.is_true(&media_files.get()).await?
        {
            return world
                .call(
                    &warned,
                    "__call__",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("standalone send skipped (empty text and no media) for ");
                        shown_2 +=
                            &shown(world, &world.get(&t.get(), "where").await?, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await;
        }
        let coro = world.call(&send, "__call__", Args::default()).await?;
        let mut done_3 = block(async {
            return Ok(Flow::Return(Val::tuple([
                call(world, "asyncio:run", Args::new([coro.clone()])).await?,
                Val::None,
            ])));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:TimeoutError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(&in_flight, "__call__", Args::new([send_timeout.get()]))
                            .await?,
                    ));
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:RuntimeError")?).await? {
                let run_err = Val::from(error_4.clone());
                done_3 = block(async {
                    world.call(&coro, "close", Args::default()).await?;
                    if world
                        .is_true(
                            &world
                                .call(
                                    &world
                                        .look_up("cron.scheduler_delivery_standalone:_sched")
                                        .await?,
                                    "_interpreter_shutting_down",
                                    Args::new([run_err.clone()]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(
                            world
                                .call(&warned, "__call__", Args::new([shutdown_msg.clone()]))
                                .await?,
                        ));
                    }
                    let mut done_5 = block(async {
                        let pool = call(
                            world,
                            "concurrent.futures:ThreadPoolExecutor",
                            Args::default().with("max_workers", Val::Int(1)),
                        )
                        .await?;
                        let done_6 = block(async {
                            return Ok(Flow::Return(Val::tuple([
                                world
                                    .call(
                                        &world
                                            .call(
                                                &pool,
                                                "submit",
                                                Args::new([
                                                    world
                                                        .get(
                                                            &call(
                                                                world,
                                                                "contextvars:copy_context",
                                                                Args::default(),
                                                            )
                                                            .await?,
                                                            "run",
                                                        )
                                                        .await?,
                                                    world.look_up("asyncio:run").await?,
                                                    world
                                                        .call(&send, "__call__", Args::default())
                                                        .await?,
                                                ]),
                                            )
                                            .await?,
                                        "result",
                                        Args::default().with(
                                            "timeout",
                                            op(
                                                world,
                                                Op::Sub,
                                                &op(
                                                    world,
                                                    Op::Add,
                                                    &Val::Int(30),
                                                    &send_timeout.get(),
                                                )
                                                .await?,
                                                &base_timeout,
                                            )
                                            .await?,
                                        ),
                                    )
                                    .await?,
                                Val::None,
                            ])));
                        })
                        .await;
                        block(async {
                            world
                                .call(
                                    &pool,
                                    "shutdown",
                                    Args::default().with("wait", Val::Bool(false)),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await?;
                        match done_6? {
                            flow @ Flow::Return(_) => return Ok(flow),
                            Flow::Next | Flow::Break | Flow::Continue => {}
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_8) = &done_5 {
                        let error_8 = error_8.clone();
                        if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                            let e = Val::from(error_8.clone());
                            done_5 = block(async {
                                if world
                                    .is_true(
                                        &world
                                            .call(
                                                &world
                                                    .look_up(
                                                        "cron.scheduler_delivery_standalone:_sched",
                                                    )
                                                    .await?,
                                                "_interpreter_shutting_down",
                                                Args::new([e.clone()]),
                                            )
                                            .await?,
                                    )
                                    .await?
                                {
                                    return Ok(Flow::Return(
                                        world
                                            .call(
                                                &warned,
                                                "__call__",
                                                Args::new([shutdown_msg.clone()]),
                                            )
                                            .await?,
                                    ));
                                }
                                if world
                                    .is_instance(&e, &world.name("builtins:TimeoutError")?)
                                    .await?
                                {
                                    return Ok(Flow::Return(
                                        world
                                            .call(
                                                &in_flight,
                                                "__call__",
                                                Args::new([op(
                                                    world,
                                                    Op::Sub,
                                                    &op(
                                                        world,
                                                        Op::Add,
                                                        &Val::Int(30),
                                                        &send_timeout.get(),
                                                    )
                                                    .await?,
                                                    &base_timeout,
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                    ));
                                }
                                return Ok(Flow::Return(
                                    world
                                        .call(&failed, "__call__", Args::new([e.clone()]))
                                        .await?,
                                ));
                            })
                            .await;
                        }
                    }
                    match done_5? {
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Next | Flow::Break | Flow::Continue => {}
                    }
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_4.clone());
                done_3 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(&failed, "__call__", Args::new([e.clone()]))
                            .await?,
                    ));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery_standalone:_standalone_send.<locals>._send`
fn standalone_send_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let send_to_platform = locals.shared("_send_to_platform");
        let content = locals.shared("content");
        let media_files = locals.shared("media_files");
        let send_timeout = locals.shared("send_timeout");
        let t = locals.shared("t");
        world
            .wait(
                call(
                    world,
                    "asyncio:wait_for",
                    Args::new([world
                        .call(
                            &send_to_platform.get(),
                            "__call__",
                            Args::new([
                                world.get(&t.get(), "platform").await?,
                                world.get(&t.get(), "pconfig").await?,
                                world.get(&t.get(), "chat_id").await?,
                                content.get(),
                            ])
                            .with("thread_id", world.get(&t.get(), "thread_id").await?)
                            .with("media_files", media_files.get())
                            .with("notify", world.get(&t.get(), "notify_delivery").await?)
                            .with(
                                "force_document",
                                world.get(&t.get(), "force_document").await?,
                            ),
                        )
                        .await?])
                    .with("timeout", send_timeout.get()),
                )
                .await?,
            )
            .await
    })
}

/// `cron.scheduler_delivery_standalone:_standalone_send.<locals>._warned`
fn standalone_send_warned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let job = locals.shared("job");
        world
            .call(
                &world
                    .look_up("cron.scheduler_delivery_standalone:logger")
                    .await?,
                "warning",
                Args::new([
                    text("Job '%s': %s"),
                    item(world, &job.get(), &text("id")).await?,
                    msg.clone(),
                ]),
            )
            .await?;
        Ok(Val::tuple([Val::None, msg.clone()]))
    })
}

/// `cron.scheduler_delivery_standalone:_standalone_send.<locals>._failed`
fn standalone_send_failed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let e = locals.take("e");
        let job = locals.shared("job");
        let t = locals.shared("t");
        let msg = {
            let mut shown_1 = String::new();
            shown_1.push_str("delivery to ");
            shown_1 += &shown(world, &world.get(&t.get(), "where").await?, ' ', "").await?;
            shown_1.push_str(" failed: ");
            shown_1 += &shown(world, &e, ' ', "").await?;
            Val::from(shown_1)
        };
        world
            .call(
                &world
                    .look_up("cron.scheduler_delivery_standalone:logger")
                    .await?,
                "error",
                Args::new([
                    text("Job '%s': %s"),
                    item(world, &job.get(), &text("id")).await?,
                    msg.clone(),
                ])
                .with("exc_info", e.clone()),
            )
            .await?;
        let request_never_left = world
            .look_up("gateway.platforms._shared:request_never_left")
            .await?;
        let new_3 = {
            let first_2 = world.get(&t.get(), "standalone_in_flight").await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .call(&request_never_left, "__call__", Args::new([e.clone()]))
                                .await?,
                        )
                        .await?),
                )
            }
        };
        world.set(&t.get(), "standalone_in_flight", new_3).await?;
        Ok(Val::tuple([Val::None, msg.clone()]))
    })
}

/// `cron.scheduler_delivery_standalone:_standalone_send.<locals>._in_flight`
fn standalone_send_in_flight(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let seconds = locals.take("seconds");
        let job = locals.shared("job");
        let t = locals.shared("t");
        let msg = {
            let mut shown_1 = String::new();
            shown_1.push_str("standalone send to ");
            shown_1 += &shown(world, &world.get(&t.get(), "where").await?, ' ', "").await?;
            shown_1.push_str(" timed out after ");
            shown_1 += &shown(world, &seconds, ' ', "g").await?;
            shown_1.push_str("s (the send may still be in flight)");
            Val::from(shown_1)
        };
        world
            .call(
                &world
                    .look_up("cron.scheduler_delivery_standalone:logger")
                    .await?,
                "error",
                Args::new([
                    text("Job '%s': %s"),
                    item(world, &job.get(), &text("id")).await?,
                    msg.clone(),
                ]),
            )
            .await?;
        let new_2 = Val::Bool(true);
        world.set(&t.get(), "standalone_in_flight", new_2).await?;
        Ok(Val::tuple([Val::None, msg.clone()]))
    })
}

/// `cron.scheduler_delivery_standalone:_queue_for_live_reconnect`
fn queue_for_live_reconnect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let content = locals.take("content");
        let media_files = locals.take("media_files");
        let delivery_errors = locals.take("delivery_errors");
        let mut queued = Val::Bool(false);
        let mut done_1 = block(async {
let compute_obligation_id = world.look_up("gateway.delivery_ledger:compute_obligation_id").await?;
let is_reconnect_only = world.look_up("gateway.delivery_ledger:is_reconnect_only").await?;
let ledger_enabled = world.look_up("gateway.delivery_ledger:ledger_enabled").await?;
let mark_failed = world.look_up("gateway.delivery_ledger:mark_failed").await?;
let record_obligation = world.look_up("gateway.delivery_ledger:record_obligation").await?;
let retryable_live_rejection = { let first_2 = world.call(&is_reconnect_only, "__call__", Args::new([world.get(&t, "live_error").await?])).await?;
if world.is_true(&first_2).await? { first_2 } else { Val::Bool(matches!(world.get(&t, "live_retryable").await?, Val::Bool(true)) && (contains(world, &world.look_up("cron.scheduler_delivery_standalone:_PRE_SEND_LIVE_REJECTIONS").await?, &world.get(&t, "live_error").await?).await?)) } };
if !world.is_true(&retryable_live_rejection).await? || !(world.is_true(&world.call(&ledger_enabled, "__call__", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
let session_key = op(world, Op::Add, &{ let mut shown_3 = String::new();
shown_3.push_str("cron:");
shown_3 += &shown(world, &world.get(&t, "platform_name").await?, ' ', "").await?;
shown_3.push_str(":");
shown_3 += &shown(world, &world.get(&t, "chat_id").await?, ' ', "").await?;
Val::from(shown_3) }, &if world.is_true(&world.get(&t, "thread_id").await?).await? { { let mut shown_4 = String::new();
shown_4.push_str(":");
shown_4 += &shown(world, &world.get(&t, "thread_id").await?, ' ', "").await?;
Val::from(shown_4) } } else { text("") }).await?;
let obligation_id = world.call(&compute_obligation_id, "__call__", Args::new([session_key.clone(), { let mut shown_5 = String::new();
shown_5.push_str("job:");
shown_5 += &shown(world, &world.call(&world.get(&t, "job").await?, "get", Args::new([text("id"), text("?")])).await?, ' ', "").await?;
Val::from(shown_5) }, content.clone()])).await?;
world.call(&record_obligation, "__call__", Args::default().with("obligation_id", obligation_id.clone()).with("session_key", session_key.clone()).with("platform", world.get(&t, "platform_name").await?).with("chat_id", call(world, "builtins:str", Args::new([world.get(&t, "chat_id").await?])).await?).with("thread_id", world.get(&t, "thread_id").await?).with("content", content.clone()).with("routing_metadata", { let new_6 = NewDict::default();
new_6.put(text("profile"), world.call(&world.look_up("cron.scheduler_delivery_standalone:profiles").await?, "get_active_profile_name", Args::default()).await?);
new_6.done() }).with("adapter_profile", call(world, "builtins:getattr", Args::new([call(world, "builtins:getattr", Args::new([world.get(&t, "transport").await?, text("adapter"), Val::None])).await?, text("_owner_profile"), Val::None])).await?)).await?;
queued = Val::Bool(true);
world.call(&mark_failed, "__call__", Args::new([obligation_id.clone(), call(world, "builtins:str", Args::new([world.get(&t, "live_error").await?])).await?])).await?;
let adapter = call(world, "builtins:getattr", Args::new([world.get(&t, "transport").await?, text("adapter"), Val::None])).await?;
let schedule = call(world, "builtins:getattr", Args::new([call(world, "builtins:getattr", Args::new([adapter.clone(), text("gateway_runner"), Val::None])).await?, text("_schedule_flood_redelivery"), Val::None])).await?;
let loop_ = call(world, "builtins:getattr", Args::new([t.clone(), text("loop"), Val::None])).await?;
if world.is_true(&call(world, "builtins:callable", Args::new([schedule.clone()])).await?).await? && !loop_.is_none() {
world.call(&loop_, "call_soon_threadsafe", Args::new([call(world, "functools:partial", Args::new([schedule.clone(), world.get(&t, "platform_name").await?]).with("profile", call(world, "builtins:getattr", Args::new([adapter.clone(), text("_owner_profile"), Val::None])).await?)).await?])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("cron.scheduler_delivery_standalone:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Job '%s': could not queue %s for post-reconnect redelivery"),
                                world
                                    .call(
                                        &world.get(&t, "job").await?,
                                        "get",
                                        Args::new([text("id")]),
                                    )
                                    .await?,
                                world.get(&t, "where").await?,
                            ])
                            .with("exc_info", error_7.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(queued.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut note = {
            let mut shown_8 = String::new();
            shown_8.push_str("queued text for ");
            shown_8 += &shown(world, &world.get(&t, "where").await?, ' ', "").await?;
            shown_8.push_str(" for redelivery once the live adapter reconnects");
            Val::from(shown_8)
        };
        if world.is_true(&media_files).await? {
            note = change(world, Op::Add, &note, &{
                let mut shown_9 = String::new();
                shown_9.push_str(" (");
                shown_9 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([media_files.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_9.push_str(" attachment(s) not queued)");
                Val::from(shown_9)
            })
            .await?;
        }
        world
            .call(
                &world
                    .look_up("cron.scheduler_delivery_standalone:logger")
                    .await?,
                "warning",
                Args::new([
                    text("Job '%s': %s"),
                    world
                        .call(&world.get(&t, "job").await?, "get", Args::new([text("id")]))
                        .await?,
                    note.clone(),
                ]),
            )
            .await?;
        world
            .call(&delivery_errors, "append", Args::new([note.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_delivery_standalone:_standalone_send",
        standalone_send
    ),
    code!(
        "cron.scheduler_delivery_standalone:_standalone_send.<locals>._send",
        standalone_send_send
    ),
    code!(
        "cron.scheduler_delivery_standalone:_standalone_send.<locals>._warned",
        standalone_send_warned
    ),
    code!(
        "cron.scheduler_delivery_standalone:_standalone_send.<locals>._failed",
        standalone_send_failed
    ),
    code!(
        "cron.scheduler_delivery_standalone:_standalone_send.<locals>._in_flight",
        standalone_send_in_flight
    ),
    code!(
        "cron.scheduler_delivery_standalone:_queue_for_live_reconnect",
        queue_for_live_reconnect
    ),
];
