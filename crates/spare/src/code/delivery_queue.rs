//! `cron.delivery_queue` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.delivery_queue:queue_path`
fn queue_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        if !world
            .look_up("cron.delivery_queue:DELIVERY_DB")
            .await?
            .is_none()
        {
            return world.look_up("cron.delivery_queue:DELIVERY_DB").await;
        }
        let root = if !home.is_none() {
            call(world, "cron.delivery_queue:Path", Args::new([home.clone()])).await?
        } else {
            call(
                world,
                "cron.delivery_queue:get_hermes_home",
                Args::default(),
            )
            .await?
        };
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world.call(&root, "resolve", Args::default()).await?,
                &text("cron"),
            )
            .await?,
            &text("deliveries.db"),
        )
        .await
    })
}

/// `cron.delivery_queue:enqueue`
fn enqueue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let job = locals.take("job");
        let content = locals.take("content");
        let for_failure = locals.take("for_failure");
        let mut row = Val::None;
        let scope_1 = call(world, "cron.delivery_queue:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
world.call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")])).await?;
let tombstone = world.call(&world.call(&conn, "execute", Args::new([text("SELECT terminal_status, finished_at FROM delivery_tombstones WHERE execution_id=?"), Val::tuple([call(world, "builtins:str", Args::new([execution_id.clone()])).await?])])).await?, "fetchone", Args::default()).await?;
if !tombstone.is_none() {
return Ok(Flow::Return({ let new_4 = NewDict::default();
new_4.put(text("execution_id"), call(world, "builtins:str", Args::new([execution_id.clone()])).await?);
new_4.put(text("status"), item(world, &tombstone, &text("terminal_status")).await?);
new_4.put(text("finished_at"), item(world, &tombstone, &text("finished_at")).await?);
new_4.done() }));
}
world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO deliveries\n               (execution_id, job_json, content, for_failure, status, created_at)\n               VALUES (?, ?, ?, ?, 'pending', ?)"), Val::tuple([call(world, "builtins:str", Args::new([execution_id.clone()])).await?, call(world, "json:dumps", Args::new([job.clone()]).with("ensure_ascii", Val::Bool(false)).with("sort_keys", Val::Bool(true))).await?, call(world, "builtins:str", Args::new([content.clone()])).await?, call(world, "builtins:int", Args::new([call(world, "builtins:bool", Args::new([for_failure.clone()])).await?])).await?, world.call(&call(world, "cron.delivery_queue:_hermes_now", Args::default()).await?, "isoformat", Args::default()).await?])])).await?;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM deliveries WHERE execution_id=?"), Val::tuple([call(world, "builtins:str", Args::new([execution_id.clone()])).await?])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:dict", Args::new([row.clone()])).await
    })
}

/// `cron.delivery_queue:drain`
fn drain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let send = locals.take("send");
        let limit = locals.take("limit");
        let execution_id = locals.take("execution_id");
        call(
            world,
            "cron.delivery_queue:recover_abandoned",
            Args::default(),
        )
        .await?;
        let mut processed = Val::Int(0);
        let mut error = Val::None;
        let mut exc = Val::None;
        let mut record_delivery_result = Val::None;
        let mut settle_quietly = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([call(
                    world,
                    "builtins:max",
                    Args::new([Val::Int(0), limit.clone()]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let row = call(
                world,
                "cron.delivery_queue:claim_next",
                Args::default().with("execution_id", execution_id.clone()),
            )
            .await?;
            if row.is_none() {
                break;
            }
            let scope_3 = world.look_up("cron.delivery_queue:_lock").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(
                        &world
                            .look_up("cron.delivery_queue:_ACTIVE_DELIVERIES")
                            .await?,
                        "add",
                        Args::new([item(world, &row, &text("execution_id")).await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let done_5 = block(async {
                let mut done_6 = block(async {
                    error = world
                        .call(
                            &send,
                            "__call__",
                            Args::new([
                                item(world, &row, &text("job")).await?,
                                item(world, &row, &text("content")).await?,
                                call(
                                    world,
                                    "builtins:bool",
                                    Args::new([item(world, &row, &text("for_failure")).await?]),
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.name("builtins:BaseException")?).await? {
                        exc = Val::from(error_7.clone());
                        done_6 = block(async {
                            error = {
                                let mut shown_8 = String::new();
                                shown_8 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(world, "builtins:type", Args::new([exc.clone()]))
                                                .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_8.push_str(": ");
                                shown_8 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_8)
                            };
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_6? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "cron.delivery_queue:_finish",
                            Args::new([item(world, &row, &text("execution_id")).await?])
                                .with("error", error.clone())
                                .with(
                                    "suppressed",
                                    call(
                                        world,
                                        "builtins:bool",
                                        Args::new([world
                                            .call(
                                                &item(world, &row, &text("job")).await?,
                                                "get",
                                                Args::new([text(
                                                    "_notification_all_targets_suppressed",
                                                )]),
                                            )
                                            .await?]),
                                    )
                                    .await?,
                                ),
                        )
                        .await?,
                    )
                    .await?
                {
                    record_delivery_result = world
                        .look_up("cron.delivery_outcome:record_delivery_result")
                        .await?;
                    settle_quietly = world
                        .look_up("cron.delivery_outcome:settle_quietly")
                        .await?;
                    if world.is_true(&error).await?
                        || !(world
                            .is_true(
                                &world
                                    .call(
                                        &item(world, &row, &text("job")).await?,
                                        "get",
                                        Args::new([text("_notification_all_targets_suppressed")]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        world
                            .call(
                                &record_delivery_result,
                                "__call__",
                                Args::new([
                                    item(world, &row, &text("job")).await?,
                                    item(world, &row, &text("execution_id")).await?,
                                    error.clone(),
                                ])
                                .with(
                                    "for_failure",
                                    call(
                                        world,
                                        "builtins:bool",
                                        Args::new([item(world, &row, &text("for_failure")).await?]),
                                    )
                                    .await?,
                                ),
                            )
                            .await?;
                    }
                    world
                        .call(
                            &settle_quietly,
                            "__call__",
                            Args::new([
                                world
                                    .call(
                                        &item(world, &row, &text("job")).await?,
                                        "get",
                                        Args::new([text("id")]),
                                    )
                                    .await?,
                                item(world, &row, &text("execution_id")).await?,
                            ]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            let end_9 = block(async {
                let scope_10 = world.look_up("cron.delivery_queue:_lock").await?;
                enter(world, &scope_10).await?;
                let done_11 = block(async {
                    world
                        .call(
                            &world
                                .look_up("cron.delivery_queue:_ACTIVE_DELIVERIES")
                                .await?,
                            "discard",
                            Args::new([item(world, &row, &text("execution_id")).await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_10, done_11).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await?;
            match end_9 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            processed = change(world, Op::Add, &processed, &Val::Int(1)).await?;
        }
        Ok(processed.clone())
    })
}

/// `cron.delivery_queue:_terminalize_wait_timeout`
fn terminalize_wait_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let now = world
            .call(
                &call(world, "cron.delivery_queue:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let uncertain_error = text(
            "timed out while gateway delivery was in progress; outcome is unknown and was not retried",
        );
        let mut row = Val::None;
        let scope_1 = call(world, "cron.delivery_queue:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status FROM deliveries WHERE execution_id=?"), Val::tuple([call(world, "builtins:str", Args::new([execution_id.clone()])).await?])])).await?, "fetchone", Args::default()).await?;
if !row.is_none() && (equal(world, &item(world, &row, &text("status")).await?, &text("pending")).await?) {
world.call(&world.look_up("cron.delivery_queue:logger").await?, "warning", Args::new([text("Cron delivery %s: no live gateway within the wait budget; left queued for the next gateway"), execution_id.clone()])).await?;
return Ok(Flow::Return(text("")));
}
world.call(&conn, "execute", Args::new([text("UPDATE deliveries SET status='unknown', finished_at=?, error=?\n               WHERE execution_id=? AND status='delivering'"), Val::tuple([now.clone(), uncertain_error.clone(), call(world, "builtins:str", Args::new([execution_id.clone()])).await?])])).await?;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, error FROM deliveries WHERE execution_id=?"), Val::tuple([call(world, "builtins:str", Args::new([execution_id.clone()])).await?])])).await?, "fetchone", Args::default()).await?;
call(world, "cron.delivery_queue:_prune_terminal_unlocked", Args::new([conn.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if row.is_none() {
            return Ok(text("timed out waiting for live gateway delivery"));
        }
        if contains(
            world,
            &set(world, vec![text("delivered"), text("suppressed")]).await?,
            &item(world, &row, &text("status")).await?,
        )
        .await?
        {
            return Ok(text(""));
        }
        call(
            world,
            "builtins:str",
            Args::new([{
                let first_5 = item(world, &row, &text("error")).await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("delivery ");
                        shown_4 +=
                            &shown(world, &item(world, &row, &text("status")).await?, ' ', "")
                                .await?;
                        Val::from(shown_4)
                    }
                }
            }]),
        )
        .await
    })
}

/// `cron.delivery_queue:enqueue_and_wait`
fn enqueue_and_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.shared("execution_id");
        let job = locals.take("job");
        let content = locals.take("content");
        let for_failure = locals.take("for_failure");
        let timeout = locals.take("timeout");
        let upload_timeout = locals.take("upload_timeout");
        let queued = call(
            world,
            "cron.delivery_queue:enqueue",
            Args::new([execution_id.get(), job.clone(), content.clone()])
                .with("for_failure", for_failure.clone()),
        )
        .await?;
        if contains(
            world,
            &world.look_up("cron.delivery_queue:_TERMINAL").await?,
            &item(world, &queued, &text("status")).await?,
        )
        .await?
        {
            return Ok(
                if contains(
                    world,
                    &set(world, vec![text("delivered"), text("suppressed")]).await?,
                    &item(world, &queued, &text("status")).await?,
                )
                .await?
                {
                    Val::None
                } else {
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_2 = world
                                .call(&queued, "get", Args::new([text("error")]))
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                {
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("delivery ");
                                    shown_1 += &shown(
                                        world,
                                        &item(world, &queued, &text("status")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_1)
                                }
                            }
                        }]),
                    )
                    .await?
                },
            );
        }
        let wait_timeout = if timeout.is_none() {
            world
                .look_up("cron.delivery_queue:DEFAULT_DELIVERY_WAIT_TIMEOUT_SECONDS")
                .await?
        } else {
            call(
                world,
                "builtins:max",
                Args::new([Val::Float(0.0), timeout.clone()]),
            )
            .await?
        };
        let next_stamp = Shared::of(Val::Float(0.0));
        let terminal_row = world.closure(
            "cron.delivery_queue:enqueue_and_wait.<locals>._terminal_row",
            &[],
            enqueue_and_wait_terminal_row,
            vec![],
            &[("execution_id", &execution_id), ("next_stamp", &next_stamp)],
        );
        let mut row = call(
            world,
            "cron.delivery_queue:poll_until",
            Args::new([terminal_row.clone(), wait_timeout.clone(), Val::Float(1.0)]),
        )
        .await?;
        if row.is_none()
            && (ordered(
                world,
                &upload_timeout,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            let current = call(
                world,
                "cron.delivery_queue:get_status",
                Args::new([execution_id.get()]),
            )
            .await?;
            if world.is_true(&current).await?
                && (equal(
                    world,
                    &item(world, &current, &text("status")).await?,
                    &text("pending"),
                )
                .await?)
            {
                return Ok(Val::None);
            }
            row = call(
                world,
                "cron.delivery_queue:poll_until",
                Args::new([
                    terminal_row.clone(),
                    upload_timeout.clone(),
                    Val::Float(1.0),
                ]),
            )
            .await?;
        }
        if row.is_none() {
            return Ok({
                let first_3 = call(
                    world,
                    "cron.delivery_queue:_terminalize_wait_timeout",
                    Args::new([execution_id.get()]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::None
                }
            });
        }
        Ok(
            if contains(
                world,
                &set(world, vec![text("delivered"), text("suppressed")]).await?,
                &item(world, &row, &text("status")).await?,
            )
            .await?
            {
                Val::None
            } else {
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_5 = world.call(&row, "get", Args::new([text("error")])).await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("delivery ");
                                shown_4 += &shown(
                                    world,
                                    &item(world, &row, &text("status")).await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_4)
                            }
                        }
                    }]),
                )
                .await?
            },
        )
    })
}

/// `cron.delivery_queue:enqueue_and_wait.<locals>._terminal_row`
fn enqueue_and_wait_terminal_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.shared("execution_id");
        let next_stamp = locals.shared("next_stamp");
        let row = call(
            world,
            "cron.delivery_queue:get_status",
            Args::new([execution_id.get()]),
        )
        .await?;
        if world.is_true(&row).await?
            && (equal(
                world,
                &item(world, &row, &text("status")).await?,
                &text("delivering"),
            )
            .await?)
            && (ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &next_stamp.get(),
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            next_stamp.set(
                op(
                    world,
                    Op::Add,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &Val::Int(60),
                )
                .await?,
            );
            let mut done_1 = block(async {
                call(
                    world,
                    "cron.delivery_queue:touch_execution_progress",
                    Args::new([execution_id.get()]),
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
                                &world.look_up("cron.delivery_queue:logger").await?,
                                "debug",
                                Args::new([
                                    text("Cron delivery %s: progress stamp failed"),
                                    execution_id.get(),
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
        }
        Ok(
            if world.is_true(&row).await?
                && (contains(
                    world,
                    &world.look_up("cron.delivery_queue:_TERMINAL").await?,
                    &item(world, &row, &text("status")).await?,
                )
                .await?)
            {
                row.clone()
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.delivery_queue:queue_path", queue_path),
    code!("cron.delivery_queue:enqueue", enqueue),
    code!("cron.delivery_queue:drain", drain),
    code!(
        "cron.delivery_queue:_terminalize_wait_timeout",
        terminalize_wait_timeout
    ),
    code!("cron.delivery_queue:enqueue_and_wait", enqueue_and_wait),
];
