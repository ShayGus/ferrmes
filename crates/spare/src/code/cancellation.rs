//! `cron.cancellation` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.cancellation:request_cancel`
fn request_cancel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let reason = locals.take("reason");
        let path = call(
            world,
            "cron.cancellation:_marker_path",
            Args::new([execution_id.clone()]),
        )
        .await?;
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            call(
                world,
                "cron.cancellation:_publish_first",
                Args::new([
                    path.clone(),
                    world
                        .call(
                            &world
                                .call(
                                    &{
                                        let first_1 = reason.clone();
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            world
                                                .look_up("cron.cancellation:_DEFAULT_REASON")
                                                .await?
                                        }
                                    },
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "encode",
                            Args::new([text("utf-8")]),
                        )
                        .await?,
                ]),
            )
            .await?;
        }
        call(
            world,
            "cron.cancellation:_prune_stale_markers",
            Args::default(),
        )
        .await?;
        Ok(path.clone())
    })
}

/// `cron.cancellation:cancel_requested`
fn cancel_requested(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:ValueError")?,
                world.name("builtins:OSError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "cron.cancellation:_marker_path",
                            Args::new([execution_id.clone()]),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.cancellation:clear_cancel`
fn clear_cancel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([
                world.name("builtins:ValueError")?,
                world.name("builtins:OSError")?,
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &call(
                        world,
                        "cron.cancellation:_marker_path",
                        Args::new([execution_id.clone()]),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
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
        Ok(Val::None)
    })
}

/// `cron.cancellation:_CombinedCancelEvent.__init__`
fn combined_cancel_event_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let events = locals.take("events");
        world
            .set(
                &this,
                "_events",
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &events).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let event = thing_3;
                        if !!event.is_none() {
                            continue;
                        }
                        all_1.push(event.clone());
                    }
                    all_1
                }),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.cancellation:_CombinedCancelEvent.reason`
fn combined_cancel_event_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(world, &world.get(&this, "_events").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let event = thing_2;
            if world
                .is_true(&world.call(&event, "is_set", Args::default()).await?)
                .await?
            {
                return call(
                    world,
                    "builtins:getattr",
                    Args::new([event.clone(), text("reason"), Val::None]),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `cron.cancellation:CancelRequest.__init__`
fn cancel_request_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let execution_id = locals.take("execution_id");
        world
            .set(
                &this,
                "execution_id",
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = execution_id.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            )
            .await?;
        world.set(&this, "_reason", Val::None).await?;
        Ok(Val::None)
    })
}

/// `cron.cancellation:CancelRequest.is_set`
fn cancel_request_is_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "cron.cancellation:cancel_requested",
            Args::new([world.get(&this, "execution_id").await?]),
        )
        .await
    })
}

/// `cron.cancellation:CancelRequest.reason`
fn cancel_request_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "_reason").await?.is_none() {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let recorded = world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "cron.cancellation:_marker_path",
                                    Args::new([world.get(&this, "execution_id").await?]),
                                )
                                .await?,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&recorded).await? {
                    world.set(&this, "_reason", recorded.clone()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            world
                .set(&this, "_reason", {
                    let first_3 = world.get(&this, "_reason").await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        world.look_up("cron.cancellation:_DEFAULT_REASON").await?
                    }
                })
                .await?;
        }
        world.get(&this, "_reason").await
    })
}

/// `cron.cancellation:cancel_reason`
fn cancel_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cancel_event = locals.take("cancel_event");
        Ok({
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([cancel_event.clone(), text("reason"), Val::None]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("cron fire ownership was lost")
            }
        })
    })
}

/// `cron.cancellation:finish_cancelled_run`
fn finish_cancelled_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let execution_id = locals.take("execution_id");
        let fire_owner = locals.take("fire_owner");
        let scheduler = world.look_up("cron.scheduler").await?;
        let is_retry_run = world.look_up("cron.unreachable_retry:is_retry_run").await?;
        let reason = world
            .get(
                &call(
                    world,
                    "cron.cancellation:CancelRequest",
                    Args::new([execution_id.clone()]),
                )
                .await?,
                "reason",
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &scheduler,
                        "self_removal_delivery_allowed",
                        Args::new([item(world, &job, &text("id")).await?]),
                    )
                    .await?,
            )
            .await?)
        {
            let owner = if !fire_owner.is_none() {
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("expected_fire_owner"), fire_owner.clone());
                    new_1.done()
                }
            } else {
                NewDict::default().done()
            };
            let rung = if world
                .is_true(
                    &world
                        .call(&is_retry_run, "__call__", Args::new([job.clone()]))
                        .await?,
                )
                .await?
            {
                {
                    let new_2 = NewDict::default();
                    new_2.put(text("ladder_rung"), Val::Bool(true));
                    new_2.done()
                }
            } else {
                NewDict::default().done()
            };
            world
                .call(
                    &scheduler,
                    "mark_job_run",
                    Args::new([item(world, &job, &text("id")).await?, Val::Bool(false), {
                        let mut shown_3 = String::new();
                        shown_3.push_str("Cancelled: ");
                        shown_3 += &shown(world, &reason, ' ', "").await?;
                        Val::from(shown_3)
                    }])
                    .with("status", text("cancelled"))
                    .all_named(&owner, world)
                    .await?
                    .all_named(&rung, world)
                    .await?,
                )
                .await?;
        }
        world
            .call(
                &scheduler,
                "finish_execution",
                Args::new([execution_id.clone()])
                    .with("success", Val::Bool(false))
                    .with("error", reason.clone())
                    .with("cancelled", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.cancellation:finish_lost_execution`
fn finish_lost_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let error = locals.take("error");
        let scheduler = world.look_up("cron.scheduler").await?;
        if world
            .is_true(
                &call(
                    world,
                    "cron.cancellation:cancel_requested",
                    Args::new([execution_id.clone()]),
                )
                .await?,
            )
            .await?
        {
            return world
                .call(
                    &scheduler,
                    "finish_execution",
                    Args::new([execution_id.clone()])
                        .with("success", Val::Bool(false))
                        .with(
                            "error",
                            world
                                .get(
                                    &call(
                                        world,
                                        "cron.cancellation:CancelRequest",
                                        Args::new([execution_id.clone()]),
                                    )
                                    .await?,
                                    "reason",
                                )
                                .await?,
                        )
                        .with("cancelled", Val::Bool(true)),
                )
                .await;
        }
        world
            .call(
                &scheduler,
                "finish_execution",
                Args::new([execution_id.clone()])
                    .with("success", Val::Bool(false))
                    .with("error", error.clone()),
            )
            .await
    })
}

/// `cron.cancellation:cancel_run`
fn cancel_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let reason = locals.take("reason");
        let record = call(
            world,
            "cron.cancellation:cancellable_execution",
            Args::new([job_id.clone()]),
        )
        .await?;
        if record.is_none() {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("success"), Val::Bool(true));
                new_1.put(text("cancelled"), Val::Bool(false));
                new_1.put(text("execution_id"), Val::None);
                new_1.put(
                    text("detail"),
                    text("No run of this job is in flight — nothing to cancel."),
                );
                new_1.done()
            });
        }
        call(
            world,
            "cron.cancellation:request_cancel",
            Args::new([item(world, &record, &text("id")).await?]).with("reason", reason.clone()),
        )
        .await?;
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("success"), Val::Bool(true));
            new_2.put(text("cancelled"), Val::Bool(true));
            new_2.put(
                text("execution_id"),
                item(world, &record, &text("id")).await?,
            );
            new_2.put(
                text("status"),
                world
                    .call(&record, "get", Args::new([text("status")]))
                    .await?,
            );
            new_2.put(
                text("pid"),
                world.call(&record, "get", Args::new([text("pid")])).await?,
            );
            new_2.put(
                text("detail"),
                text("Cancel requested; the run stops at its next cancel check."),
            );
            new_2.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.cancellation:request_cancel", request_cancel),
    code!("cron.cancellation:cancel_requested", cancel_requested),
    code!("cron.cancellation:clear_cancel", clear_cancel),
    code!(
        "cron.cancellation:_CombinedCancelEvent.__init__",
        combined_cancel_event_init
    ),
    code!(
        "cron.cancellation:_CombinedCancelEvent.reason",
        combined_cancel_event_reason
    ),
    code!(
        "cron.cancellation:CancelRequest.__init__",
        cancel_request_init
    ),
    code!(
        "cron.cancellation:CancelRequest.is_set",
        cancel_request_is_set
    ),
    code!(
        "cron.cancellation:CancelRequest.reason",
        cancel_request_reason
    ),
    code!("cron.cancellation:cancel_reason", cancel_reason),
    code!(
        "cron.cancellation:finish_cancelled_run",
        finish_cancelled_run
    ),
    code!(
        "cron.cancellation:finish_lost_execution",
        finish_lost_execution
    ),
    code!("cron.cancellation:cancel_run", cancel_run),
];
