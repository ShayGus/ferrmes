//! `cron.scheduler_bookkeeping` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_bookkeeping:fail_empty_response`
fn fail_empty_response(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let final_response = locals.take("final_response");
        if world.is_true(&world.get(&d, "success").await?).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = final_response.clone();
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            world.set(&d, "success", Val::Bool(false)).await?;
            world
                .set(
                    &d,
                    "error",
                    world
                        .look_up("cron.scheduler_bookkeeping:EMPTY_RESPONSE_ERROR")
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_bookkeeping:finish_interrupted_run`
fn finish_interrupted_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let execution_id = locals.take("execution_id");
        let delivery_error = locals.take("delivery_error");
        let scheduler = world.look_up("cron.scheduler").await?;
        let logger = world.get(&scheduler, "logger").await?;
        if world.is_true(&delivery_error).await? {
            let mut done_1 = block(async {
                let update_job = world.look_up("cron.jobs:update_job").await?;
                let sanitize_persisted_error = world
                    .look_up("cron.jobs_error_text:sanitize_persisted_error")
                    .await?;
                world
                    .call(
                        &update_job,
                        "__call__",
                        Args::new([item(world, &job, &text("id")).await?, {
                            let new_2 = NewDict::default();
                            new_2.put(
                                text("last_delivery_error"),
                                world
                                    .call(
                                        &sanitize_persisted_error,
                                        "__call__",
                                        Args::new([delivery_error.clone()]),
                                    )
                                    .await?,
                            );
                            new_2.done()
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_3.clone());
                    done_1 = block(async {
world.call(&logger, "debug", Args::new([text("Failed recording delivery_error for interrupted job %s: %s"), item(world, &job, &text("id")).await?, exc.clone()]).with("exc_info", error_3.clone())).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &scheduler,
                "finish_execution",
                Args::new([execution_id.clone()])
                    .with("success", Val::Bool(false))
                    .with(
                        "error",
                        text("Interrupted by gateway shutdown before terminal completion."),
                    ),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler_bookkeeping:_classify_delivery_outcome`
fn classify_delivery_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let delivery_error = locals.take("delivery_error");
        let should_deliver = locals.take("should_deliver");
        let unresolved_origin = locals.take("unresolved_origin");
        let normalized_deliver = locals.take("normalized_deliver");
        let incident_acked = locals.take("incident_acked");
        let success = locals.take("success");
        let delivery_queued = locals.take("delivery_queued");
        let notification_suppressed = locals.take("notification_suppressed");
        if world.is_true(&delivery_error).await? {
            return Ok(text("failed"));
        }
        if world.is_true(&should_deliver).await? && world.is_true(&delivery_queued).await? {
            return Ok(text("queued"));
        }
        if world.is_true(&notification_suppressed).await? {
            return Ok(text("suppressed"));
        }
        if world.is_true(&should_deliver).await? && world.is_true(&unresolved_origin).await? {
            return Ok(text("not_configured"));
        }
        if world.is_true(&should_deliver).await?
            && (!equal(world, &normalized_deliver, &text("local")).await?)
        {
            return Ok(text("delivered"));
        }
        if world.is_true(&incident_acked).await? && !world.is_true(&success).await? {
            return Ok(text("suppressed_acked"));
        }
        Ok(text("suppressed"))
    })
}

/// `cron.scheduler_bookkeeping:finish_completed_run`
fn finish_completed_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let fire_owner = locals.take("fire_owner");
        let execution_id = locals.take("execution_id");
        let recovered = locals.take("recovered");
        let adapters = locals.take("adapters");
        let scheduler = world.look_up("cron.scheduler").await?;
        let job = world.get(&d, "job").await?;
        if !(world
            .is_true(&world.get(&d, "should_deliver").await?)
            .await?)
            && world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("last_delivery_queued")]))
                        .await?,
                )
                .await?
        {
            let update_job = world.look_up("cron.jobs:update_job").await?;
            world
                .call(
                    &update_job,
                    "__call__",
                    Args::new([item(world, &job, &text("id")).await?, {
                        let new_1 = NewDict::default();
                        new_1.put(text("last_delivery_queued"), Val::None);
                        new_1.done()
                    }]),
                )
                .await?;
            put_item(world, &job, &text("last_delivery_queued"), Val::None).await?;
        }
        let mark_kwargs = {
            let new_2 = NewDict::default();
            new_2.put(
                text("delivery_error"),
                world.get(&d, "delivery_error").await?,
            );
            new_2.done()
        };
        let journal_path = world
            .look_up("cron.scheduler_authority:journal_path")
            .await?;
        let journal = world
            .call(
                &journal_path,
                "__call__",
                Args::new([item(world, &job, &text("id")).await?, execution_id.clone()]),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("no_agent")]))
                    .await?,
            )
            .await?)
        {
            put_item(
                world,
                &mark_kwargs,
                &text("execution_id"),
                execution_id.clone(),
            )
            .await?;
        }
        if !(world.is_true(&world.get(&d, "success").await?).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &job,
                            "pop",
                            Args::new([text("_model_unreachable"), Val::Bool(false)]),
                        )
                        .await?,
                )
                .await?
        {
            put_item(
                world,
                &mark_kwargs,
                &text("model_unreachable"),
                Val::Bool(true),
            )
            .await?;
        }
        if !(world.is_true(&world.get(&d, "success").await?).await?)
            && world
                .is_true(
                    &world
                        .call(
                            &job,
                            "pop",
                            Args::new([text("_session_storage_busy"), Val::Bool(false)]),
                        )
                        .await?,
                )
                .await?
        {
            put_item(world, &mark_kwargs, &text("storage_busy"), Val::Bool(true)).await?;
        }
        let is_retry_run = world.look_up("cron.unreachable_retry:is_retry_run").await?;
        if world
            .is_true(
                &world
                    .call(&is_retry_run, "__call__", Args::new([job.clone()]))
                    .await?,
            )
            .await?
        {
            put_item(world, &mark_kwargs, &text("ladder_rung"), Val::Bool(true)).await?;
        }
        let hold_s = world
            .call(
                &job,
                "pop",
                Args::new([text("_quota_hold_seconds"), Val::None]),
            )
            .await?;
        if !(world.is_true(&world.get(&d, "success").await?).await?)
            && world.is_true(&hold_s).await?
        {
            put_item(
                world,
                &mark_kwargs,
                &text("quota_hold_seconds"),
                hold_s.clone(),
            )
            .await?;
            put_item(
                world,
                &mark_kwargs,
                &text("recover_consumed_fire"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&job, "get", Args::new([text("_scheduled_instant")]))
                        .await?]),
                )
                .await?,
            )
            .await?;
        }
        if world.is_true(&world.get(&d, "success").await?).await?
            && !(world
                .is_true(&world.get(&d, "delivery_error").await?)
                .await?)
            && world
                .is_true(&world.get(&d, "should_deliver").await?)
                .await?
            && world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("last_delivery_queued")]))
                        .await?,
                )
                .await?
        {
            put_item(
                world,
                &mark_kwargs,
                &text("status"),
                text("delivery_queued"),
            )
            .await?;
        }
        if !fire_owner.is_none() {
            put_item(
                world,
                &mark_kwargs,
                &text("expected_fire_owner"),
                fire_owner.clone(),
            )
            .await?;
        }
        put_item(
            world,
            &mark_kwargs,
            &text("silent"),
            call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_3 = world.get(&d, "success").await?;
                    if world.is_true(&first_3).await? {
                        Val::Bool(
                            !(world
                                .is_true(&world.get(&d, "should_deliver").await?)
                                .await?),
                        )
                    } else {
                        first_3
                    }
                }]),
            )
            .await?,
        )
        .await?;
        if world
            .is_true(&world.get(&d, "blocked_config").await?)
            .await?
        {
            put_item(world, &mark_kwargs, &text("status"), text("blocked_config")).await?;
        }
        let marked = {
            let first_4 = world
                .call(
                    &scheduler,
                    "self_removal_delivery_allowed",
                    Args::new([item(world, &job, &text("id")).await?]),
                )
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                world
                    .call(
                        &scheduler,
                        "mark_job_run",
                        Args::new([
                            item(world, &job, &text("id")).await?,
                            world.get(&d, "success").await?,
                            world.get(&d, "error").await?,
                        ])
                        .all_named(&mark_kwargs, world)
                        .await?,
                    )
                    .await?
            }
        };
        if !fire_owner.is_none() && !world.is_true(&marked).await? {
            world
                .call(
                    &scheduler,
                    "finish_execution",
                    Args::new([execution_id.clone()])
                        .with("success", Val::Bool(false))
                        .with(
                            "error",
                            text("Fire claim ownership lost before terminal completion."),
                        ),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        let mut delivery_outcome = call(
            world,
            "cron.scheduler_bookkeeping:_classify_delivery_outcome",
            Args::default()
                .with("delivery_error", world.get(&d, "delivery_error").await?)
                .with(
                    "delivery_queued",
                    world
                        .call(&job, "get", Args::new([text("last_delivery_queued")]))
                        .await?,
                )
                .with(
                    "notification_suppressed",
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &job,
                                "get",
                                Args::new([text("_notification_all_targets_suppressed")]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .with("should_deliver", world.get(&d, "should_deliver").await?)
                .with(
                    "unresolved_origin",
                    world.get(&d, "unresolved_origin").await?,
                )
                .with(
                    "normalized_deliver",
                    world
                        .call(
                            &scheduler,
                            "_normalize_deliver_value",
                            Args::new([world
                                .call(
                                    &scheduler,
                                    "_delivery_lane_value",
                                    Args::new([job.clone()]).with(
                                        "for_failure",
                                        Val::Bool(
                                            !(world
                                                .is_true(&world.get(&d, "success").await?)
                                                .await?),
                                        ),
                                    ),
                                )
                                .await?]),
                        )
                        .await?,
                )
                .with("incident_acked", world.get(&d, "incident_acked").await?)
                .with("success", world.get(&d, "success").await?),
        )
        .await?;
        let record_delivery_result = world
            .look_up("cron.delivery_outcome:record_delivery_result")
            .await?;
        let settle_quietly = world
            .look_up("cron.delivery_outcome:settle_quietly")
            .await?;
        let settled_outcome = world
            .look_up("cron.delivery_outcome:settled_outcome")
            .await?;
        if world
            .is_true(&world.get(&d, "delivery_error").await?)
            .await?
            || (equal(world, &delivery_outcome, &text("delivered")).await?)
        {
            let external_worker = call(
                world,
                "builtins:bool",
                Args::new([call(
                    world,
                    "os:environ.get",
                    Args::new([text("_HERMES_CRON_EXTERNAL_WORKER")]),
                )
                .await?]),
            )
            .await?;
            world
                .call(
                    &record_delivery_result,
                    "__call__",
                    Args::new([
                        job.clone(),
                        execution_id.clone(),
                        world.get(&d, "delivery_error").await?,
                    ])
                    .with(
                        "for_failure",
                        Val::Bool(!(world.is_true(&world.get(&d, "success").await?).await?)),
                    )
                    .with(
                        "direct",
                        Val::Bool(adapters.is_none() && !world.is_true(&external_worker).await?),
                    ),
                )
                .await?;
        }
        if equal(world, &delivery_outcome, &text("queued")).await? {
            delivery_outcome = {
                let first_5 = world
                    .call(
                        &settled_outcome,
                        "__call__",
                        Args::new([execution_id.clone()]),
                    )
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("queued")
                }
            };
        }
        if (contains(
            world,
            &Val::tuple([text("delivered"), text("not_configured")]),
            &delivery_outcome,
        )
        .await?)
            && !(world.is_true(&world.get(&d, "success").await?).await?)
        {
            world
                .call(
                    &scheduler,
                    "_mark_incident_alerted",
                    Args::new([world.get(&d, "failure_incident_id").await?]),
                )
                .await?;
        }
        let partial = world.look_up("functools:partial").await?;
        let firer_finished_states = world
            .look_up("cron.executions:FIRER_FINISHED_STATES")
            .await?;
        let get_execution = world.look_up("cron.executions:get_execution").await?;
        let recover_receipted_execution = world
            .look_up("cron.executions:recover_receipted_execution")
            .await?;
        let finish = if world.is_true(&recovered).await? {
            world
                .call(
                    &partial,
                    "__call__",
                    Args::new([recover_receipted_execution.clone()])
                        .with("job_id", item(world, &job, &text("id")).await?),
                )
                .await?
        } else {
            world.get(&scheduler, "finish_execution").await?
        };
        let finished = world
            .call(
                &finish,
                "__call__",
                Args::new([execution_id.clone()])
                    .with("success", world.get(&d, "success").await?)
                    .with("error", world.get(&d, "error").await?)
                    .with("delivery_outcome", delivery_outcome.clone()),
            )
            .await?;
        if world.is_true(&recovered).await? && finished.is_none() {
            let current = world
                .call(
                    &get_execution,
                    "__call__",
                    Args::new([execution_id.clone()]),
                )
                .await?;
            if !current.is_none()
                && (!contains(
                    world,
                    &firer_finished_states,
                    &item(world, &current, &text("status")).await?,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
        }
        if world
            .is_true(
                &world
                    .call(&job, "get", Args::new([text("last_delivery_queued")]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &settle_quietly,
                    "__call__",
                    Args::new([item(world, &job, &text("id")).await?, execution_id.clone()]),
                )
                .await?;
        }
        world
            .call(
                &journal,
                "unlink",
                Args::default().with("missing_ok", Val::Bool(true)),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_bookkeeping:fail_empty_response",
        fail_empty_response
    ),
    code!(
        "cron.scheduler_bookkeeping:finish_interrupted_run",
        finish_interrupted_run
    ),
    code!(
        "cron.scheduler_bookkeeping:_classify_delivery_outcome",
        classify_delivery_outcome
    ),
    code!(
        "cron.scheduler_bookkeeping:finish_completed_run",
        finish_completed_run
    ),
];
