//! `persistence.authority.coordination` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.authority.coordination:turn_lease_holder_pid`
fn turn_lease_holder_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let match_ = world
            .call(
                &world
                    .look_up("persistence.authority.coordination:_HOLDER_PID")
                    .await?,
                "search",
                Args::new([{
                    let first_1 = holder.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
        if match_.is_none() {
            return Ok(Val::None);
        }
        let pid = call(
            world,
            "builtins:int",
            Args::new([world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?]),
        )
        .await?;
        Ok(
            if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                pid.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.authority.coordination:_raw_flood_wait`
fn raw_flood_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let match_ = world
            .call(
                &world
                    .look_up("persistence.authority.coordination:_RAW_FLOOD_RE")
                    .await?,
                "search",
                Args::new([{
                    let first_1 = text_.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
        if !world.is_true(&match_).await? {
            return Ok(Val::None);
        }
        let mut done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(&match_, "group", Args::new([Val::Int(1)]))
                        .await?]),
                )
                .await?,
            ));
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.coordination:is_flood_error`
fn is_flood_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let text_ = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = error.clone();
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
                "lower",
                Args::default(),
            )
            .await?;
        Ok({
            let first_2 = world
                .call(
                    &text_,
                    "startswith",
                    Args::new([world
                        .look_up("persistence.authority.coordination:_FLOOD_ERROR_PREFIX")
                        .await?]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                Val::Bool(
                    !call(
                        world,
                        "persistence.authority.coordination:_raw_flood_wait",
                        Args::new([text_.clone()]),
                    )
                    .await?
                    .is_none(),
                )
            }
        })
    })
}

/// `persistence.authority.coordination:_flood_wait_seconds`
fn flood_wait_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let text_ = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = error.clone();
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
                "lower",
                Args::default(),
            )
            .await?;
        let mut wait = world
            .look_up("persistence.authority.coordination:_FLOOD_RETRY_DEFAULT_SECONDS")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &text_,
                        "startswith",
                        Args::new([world
                            .look_up("persistence.authority.coordination:_FLOOD_ERROR_PREFIX")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            let mut done_2 = block(async {
wait = call(world, "builtins:float", Args::new([world.call(&item(world, &text_, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.authority.coordination:_FLOOD_ERROR_PREFIX").await?])).await?, Val::None, Val::None).await?).await?, "strip", Args::default()).await?])).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                    done_2 = block(async {
                        wait = world
                            .look_up(
                                "persistence.authority.coordination:_FLOOD_RETRY_DEFAULT_SECONDS",
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_2?;
        } else {
            let raw = call(
                world,
                "persistence.authority.coordination:_raw_flood_wait",
                Args::new([text_.clone()]),
            )
            .await?;
            if !raw.is_none() {
                wait = raw.clone();
            }
        }
        Ok(
            if ordered(world, &wait, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                wait.clone()
            } else {
                world
                    .look_up("persistence.authority.coordination:_FLOOD_RETRY_DEFAULT_SECONDS")
                    .await?
            },
        )
    })
}

/// `persistence.authority.coordination:flood_not_before`
fn flood_not_before(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let updated_at = locals.take("updated_at");
        let last_error = locals.take("last_error");
        let mut stamp = Val::None;
        let mut done_1 = block(async {
            stamp = call(
                world,
                "builtins:float",
                Args::new([{
                    let first_2 = updated_at.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Float(0.0)
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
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
                done_1 = block(async {
                    stamp = Val::Float(0.0);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        op(
            world,
            Op::Add,
            &stamp,
            &call(
                world,
                "persistence.authority.coordination:_flood_wait_seconds",
                Args::new([last_error.clone()]),
            )
            .await?,
        )
        .await
    })
}

/// `persistence.authority.coordination:_notify`
fn notify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let callback = locals.take("callback");
        let args_ = locals.take("args");
        if callback.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world
                .call(
                    &callback,
                    "__call__",
                    Args::default().all(&args_, world).await?,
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
                                .look_up("persistence.authority.coordination:logger")
                                .await?,
                            "debug",
                            Args::new([text("turn lease wait callback failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.authority.coordination:acquire_turn_lease_waiting`
fn acquire_turn_lease_waiting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let coordination = locals.take("coordination");
        let session_id = locals.take("session_id");
        let holder = locals.take("holder");
        let ttl_seconds = locals.take("ttl_seconds");
        let wait_seconds = locals.take("wait_seconds");
        let poll_interval_seconds = locals.take("poll_interval_seconds");
        let on_wait = locals.take("on_wait");
        let wait_notice_interval_seconds = locals.take("wait_notice_interval_seconds");
        let should_abort = locals.take("should_abort");
        let acquire_patience_s = locals.take("acquire_patience_s");
        let on_contended = locals.take("on_contended");
        let clock = locals.take("clock");
        let sleep = locals.take("sleep");
        let deadline = op(
            world,
            Op::Add,
            &world.call(&clock, "__call__", Args::default()).await?,
            &call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    call(world, "builtins:float", Args::new([wait_seconds.clone()])).await?,
                ]),
            )
            .await?,
        )
        .await?;
        let mut patience = acquire_patience_s.clone();
        let mut wait_started = Val::None;
        let mut last_notice_at = Val::None;
        let notice_every = call(
            world,
            "builtins:max",
            Args::new([
                Val::Float(0.0),
                call(
                    world,
                    "builtins:float",
                    Args::new([wait_notice_interval_seconds.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let mut now = Val::None;
        loop {
            let mut done_1 = block(async {
                if !should_abort.is_none()
                    && world
                        .is_true(
                            &world
                                .call(&should_abort, "__call__", Args::default())
                                .await?,
                        )
                        .await?
                {
                    return Ok(Flow::Return(Val::Bool(false)));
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
                                &world
                                    .look_up("persistence.authority.coordination:logger")
                                    .await?,
                                "debug",
                                Args::new([text("turn lease should_abort callback failed")])
                                    .with("exc_info", error_2.clone()),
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
            let mut done_3 = block(async {
                if world
                    .is_true(
                        &world
                            .call(
                                &coordination,
                                "try_acquire_turn_lease",
                                Args::default()
                                    .with("session_id", session_id.clone())
                                    .with("holder", holder.clone())
                                    .with("ttl_seconds", ttl_seconds.clone())
                                    .with("patience_s", patience.clone()),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &world
                        .look_up("persistence.authority.coordination:StoreContention")
                        .await?,
                )
                .await?
                {
                    done_3 = block(async {
                        call(
                            world,
                            "persistence.authority.coordination:_notify",
                            Args::new([on_contended.clone()]),
                        )
                        .await?;
                        patience = call(
                            world,
                            "builtins:min",
                            Args::new([
                                op(
                                    world,
                                    Op::Add,
                                    &acquire_patience_s,
                                    &call(
                                        world,
                                        "builtins:max",
                                        Args::new([
                                            Val::Float(0.0),
                                            call(
                                                world,
                                                "builtins:float",
                                                Args::new([poll_interval_seconds.clone()]),
                                            )
                                            .await?,
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?,
                                call(
                                    world,
                                    "builtins:max",
                                    Args::new([
                                        acquire_patience_s.clone(),
                                        op(
                                            world,
                                            Op::Sub,
                                            &deadline,
                                            &world
                                                .call(&clock, "__call__", Args::default())
                                                .await?,
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                        now = world.call(&clock, "__call__", Args::default()).await?;
                        if ordered(world, &now, &deadline, std::cmp::Ordering::is_ge).await? {
                            return Ok(Flow::Return(Val::Bool(false)));
                        }
                        world
                            .call(
                                &sleep,
                                "__call__",
                                Args::new([call(
                                    world,
                                    "builtins:min",
                                    Args::new([
                                        call(
                                            world,
                                            "random:uniform",
                                            Args::new([Val::Float(0.02), Val::Float(0.15)]),
                                        )
                                        .await?,
                                        call(
                                            world,
                                            "builtins:max",
                                            Args::new([
                                                op(world, Op::Sub, &deadline, &now).await?,
                                                Val::Float(0.001),
                                            ]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?]),
                            )
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Return(value) => return Ok(value),
                Flow::Continue => continue,
                Flow::Next | Flow::Break => {}
            }
            patience = acquire_patience_s.clone();
            now = world.call(&clock, "__call__", Args::default()).await?;
            let remaining = op(world, Op::Sub, &deadline, &now).await?;
            if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                return Ok(Val::Bool(false));
            }
            if wait_started.is_none() {
                wait_started = now.clone();
            }
            if !on_wait.is_none()
                && (last_notice_at.is_none()
                    || (equal(world, &notice_every, &Val::Float(0.0)).await?)
                    || (ordered(
                        world,
                        &op(world, Op::Sub, &now, &last_notice_at).await?,
                        &notice_every,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?))
            {
                call(
                    world,
                    "persistence.authority.coordination:_notify",
                    Args::new([
                        on_wait.clone(),
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Float(0.0),
                                op(world, Op::Sub, &now, &wait_started).await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                last_notice_at = now.clone();
            }
            world
                .call(
                    &sleep,
                    "__call__",
                    Args::new([call(
                        world,
                        "builtins:min",
                        Args::new([
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Float(0.01),
                                    call(
                                        world,
                                        "builtins:float",
                                        Args::new([poll_interval_seconds.clone()]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                            remaining.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
    })
}

/// `persistence.authority.coordination:cancelled_delegation_payload`
fn cancelled_delegation_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut event = locals.take("event");
        let mut result = locals.take("result");
        let cancelled_error = locals.take("cancelled_error");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "persistence.authority.coordination:_without_retry",
                    Args::new([event.clone()]),
                )
                .await?,
                call(
                    world,
                    "persistence.authority.coordination:_without_retry",
                    Args::new([result.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        event = part_1;
        result = part_2;
        if !cancelled_error.is_none() {
            let mut each_3 = Each::of(world, &Val::tuple([event.clone(), result.clone()])).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let payload = thing_4;
                if world
                    .is_instance(&payload, &world.name("builtins:dict")?)
                    .await?
                {
                    put_item(world, &payload, &text("error"), cancelled_error.clone()).await?;
                }
            }
        }
        if world
            .is_instance(&event, &world.name("builtins:dict")?)
            .await?
            && world
                .is_instance(&result, &world.name("builtins:dict")?)
                .await?
            && (contains(world, &event, &text("results")).await?)
            && (contains(world, &result, &text("results")).await?)
        {
            put_item(
                world,
                &event,
                &text("results"),
                item(world, &result, &text("results")).await?,
            )
            .await?;
        }
        Ok(Val::tuple([event.clone(), result.clone()]))
    })
}

/// `persistence.authority.coordination:_without_retry`
fn without_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        if !(world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(payload.clone());
        }
        let saved = call(world, "builtins:dict", Args::new([payload.clone()])).await?;
        world
            .call(&saved, "pop", Args::new([text("auto_resume"), Val::None]))
            .await?;
        world
            .call(&saved, "pop", Args::new([text("auto_gave_up"), Val::None]))
            .await?;
        world
            .call(
                &saved,
                "pop",
                Args::new([text("waiting_to_resume"), Val::None]),
            )
            .await?;
        world
            .call(
                &saved,
                "pop",
                Args::new([text("resumable_subagent_ids"), Val::None]),
            )
            .await?;
        let mut children = Val::None;
        if world
            .is_instance(
                &{
                    children = world
                        .call(&saved, "get", Args::new([text("results")]))
                        .await?;
                    children.clone()
                },
                &world.name("builtins:list")?,
            )
            .await?
        {
            put_item(
                world,
                &saved,
                &text("results"),
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &children).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let child = thing_3;
                        all_1.push(
                            call(
                                world,
                                "persistence.authority.coordination:_without_retry",
                                Args::new([child.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_1
                }),
            )
            .await?;
        }
        Ok(saved.clone())
    })
}

/// `persistence.authority.coordination:DelegationRecord.__post_init__`
fn delegation_record_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(&world.get(&this, "delegation_id").await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("DelegationRecord.delegation_id must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &world.get(&this, "delivery_attempts").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("DelegationRecord.delivery_attempts must be >= 0")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.coordination:DelegationRecovery.__post_init__`
fn delegation_recovery_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !contains(
            world,
            &world
                .look_up("persistence.authority.coordination:COMPLETION_DELIVERIES")
                .await?,
            &world.get(&this, "delivery").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("DelegationRecovery.delivery must be one of ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("persistence.authority.coordination:COMPLETION_DELIVERIES")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.coordination:CoordinationRepository.try_acquire_compression_lock`
fn coordination_repository_try_acquire_compression_lock(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.refresh_compression_lock`
fn coordination_repository_refresh_compression_lock(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.release_compression_lock`
fn coordination_repository_release_compression_lock(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.try_acquire_turn_lease`
fn coordination_repository_try_acquire_turn_lease(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.refresh_turn_lease`
fn coordination_repository_refresh_turn_lease(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.release_turn_lease`
fn coordination_repository_release_turn_lease(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.increment_hygiene_failure_streak`
fn coordination_repository_increment_hygiene_failure_streak(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.reset_hygiene_failure_streak`
fn coordination_repository_reset_hygiene_failure_streak(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.request_handoff`
fn coordination_repository_request_handoff(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.check_handoff_settled`
fn coordination_repository_check_handoff_settled(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.claim_handoff`
fn coordination_repository_claim_handoff(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.complete_handoff`
fn coordination_repository_complete_handoff(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.fail_handoff`
fn coordination_repository_fail_handoff(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.reclaim_stale_running_handoffs`
fn coordination_repository_reclaim_stale_running_handoffs(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.record_delegation_dispatch`
fn coordination_repository_record_delegation_dispatch(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.prune_delegation_ledger`
fn coordination_repository_prune_delegation_ledger(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.record_delegation_completion`
fn coordination_repository_record_delegation_completion(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.record_unit_child`
fn coordination_repository_record_unit_child(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.recover_abandoned_delegations`
fn coordination_repository_recover_abandoned_delegations(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.take_replayable_completions`
fn coordination_repository_take_replayable_completions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.sweep_orphaned_completions`
fn coordination_repository_sweep_orphaned_completions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.claim_delivery`
fn coordination_repository_claim_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.release_delivery`
fn coordination_repository_release_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.defer_delivery`
fn coordination_repository_defer_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.drop_delivery`
fn coordination_repository_drop_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.complete_delivery`
fn coordination_repository_complete_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.mark_delegation_delivered`
fn coordination_repository_mark_delegation_delivered(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.reopen_admitted_completion`
fn coordination_repository_reopen_admitted_completion(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.delete_unscheduled_delegation`
fn coordination_repository_delete_unscheduled_delegation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.record_delivery_obligation`
fn coordination_repository_record_delivery_obligation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.record_crash_left_reply`
fn coordination_repository_record_crash_left_reply(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.mark_obligation_attempting`
fn coordination_repository_mark_obligation_attempting(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.mark_obligation_delivered`
fn coordination_repository_mark_obligation_delivered(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.mark_obligation_failed`
fn coordination_repository_mark_obligation_failed(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.release_runtime_obligation_claim`
fn coordination_repository_release_runtime_obligation_claim(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.sweep_recoverable_obligations`
fn coordination_repository_sweep_recoverable_obligations(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.sweep_failed_obligations_for_runtime`
fn coordination_repository_sweep_failed_obligations_for_runtime(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.get_compression_lock_holder`
fn coordination_repository_get_compression_lock_holder(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.turn_lease_expires_at`
fn coordination_repository_turn_lease_expires_at(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_active_turn_lease_ids`
fn coordination_repository_list_active_turn_lease_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_unexpired_turn_lease_holders`
fn coordination_repository_list_unexpired_turn_lease_holders(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_active_delegation_owners`
fn coordination_repository_list_active_delegation_owners(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.get_handoff`
fn coordination_repository_get_handoff(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_pending_handoffs`
fn coordination_repository_list_pending_handoffs(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.has_pending_handoffs`
fn coordination_repository_has_pending_handoffs(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.get_delegation`
fn coordination_repository_get_delegation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_finished_delegations`
fn coordination_repository_list_finished_delegations(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_owned_failed_obligations`
fn coordination_repository_list_owned_failed_obligations(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_inflight_delegations`
fn coordination_repository_list_inflight_delegations(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.has_replayable_completions`
fn coordination_repository_has_replayable_completions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_orphan_completion_owners`
fn coordination_repository_list_orphan_completion_owners(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_orphan_completions`
fn coordination_repository_list_orphan_completions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_orphan_completion_offers`
fn coordination_repository_list_orphan_completion_offers(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.get_admitted_completion`
fn coordination_repository_get_admitted_completion(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_obligation_owners`
fn coordination_repository_list_obligation_owners(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_runtime_retry_candidates`
fn coordination_repository_list_runtime_retry_candidates(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.coordination:CoordinationRepository.list_pending_obligation_sessions`
fn coordination_repository_list_pending_obligation_sessions(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.authority.coordination:turn_lease_holder_pid",
        turn_lease_holder_pid
    ),
    code!(
        "persistence.authority.coordination:_raw_flood_wait",
        raw_flood_wait
    ),
    code!(
        "persistence.authority.coordination:is_flood_error",
        is_flood_error
    ),
    code!(
        "persistence.authority.coordination:_flood_wait_seconds",
        flood_wait_seconds
    ),
    code!(
        "persistence.authority.coordination:flood_not_before",
        flood_not_before
    ),
    code!("persistence.authority.coordination:_notify", notify),
    code!(
        "persistence.authority.coordination:acquire_turn_lease_waiting",
        acquire_turn_lease_waiting
    ),
    code!(
        "persistence.authority.coordination:cancelled_delegation_payload",
        cancelled_delegation_payload
    ),
    code!(
        "persistence.authority.coordination:_without_retry",
        without_retry
    ),
    code!(
        "persistence.authority.coordination:DelegationRecord.__post_init__",
        delegation_record_post_init
    ),
    code!(
        "persistence.authority.coordination:DelegationRecovery.__post_init__",
        delegation_recovery_post_init
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.try_acquire_compression_lock",
        coordination_repository_try_acquire_compression_lock
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.refresh_compression_lock",
        coordination_repository_refresh_compression_lock
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.release_compression_lock",
        coordination_repository_release_compression_lock
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.try_acquire_turn_lease",
        coordination_repository_try_acquire_turn_lease
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.refresh_turn_lease",
        coordination_repository_refresh_turn_lease
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.release_turn_lease",
        coordination_repository_release_turn_lease
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.increment_hygiene_failure_streak",
        coordination_repository_increment_hygiene_failure_streak
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.reset_hygiene_failure_streak",
        coordination_repository_reset_hygiene_failure_streak
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.request_handoff",
        coordination_repository_request_handoff
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.check_handoff_settled",
        coordination_repository_check_handoff_settled
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.claim_handoff",
        coordination_repository_claim_handoff
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.complete_handoff",
        coordination_repository_complete_handoff
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.fail_handoff",
        coordination_repository_fail_handoff
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.reclaim_stale_running_handoffs",
        coordination_repository_reclaim_stale_running_handoffs
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.record_delegation_dispatch",
        coordination_repository_record_delegation_dispatch
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.prune_delegation_ledger",
        coordination_repository_prune_delegation_ledger
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.record_delegation_completion",
        coordination_repository_record_delegation_completion
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.record_unit_child",
        coordination_repository_record_unit_child
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.recover_abandoned_delegations",
        coordination_repository_recover_abandoned_delegations
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.take_replayable_completions",
        coordination_repository_take_replayable_completions
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.sweep_orphaned_completions",
        coordination_repository_sweep_orphaned_completions
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.claim_delivery",
        coordination_repository_claim_delivery
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.release_delivery",
        coordination_repository_release_delivery
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.defer_delivery",
        coordination_repository_defer_delivery
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.drop_delivery",
        coordination_repository_drop_delivery
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.complete_delivery",
        coordination_repository_complete_delivery
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.mark_delegation_delivered",
        coordination_repository_mark_delegation_delivered
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.reopen_admitted_completion",
        coordination_repository_reopen_admitted_completion
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.delete_unscheduled_delegation",
        coordination_repository_delete_unscheduled_delegation
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.record_delivery_obligation",
        coordination_repository_record_delivery_obligation
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.record_crash_left_reply",
        coordination_repository_record_crash_left_reply
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.mark_obligation_attempting",
        coordination_repository_mark_obligation_attempting
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.mark_obligation_delivered",
        coordination_repository_mark_obligation_delivered
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.mark_obligation_failed",
        coordination_repository_mark_obligation_failed
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.release_runtime_obligation_claim",
        coordination_repository_release_runtime_obligation_claim
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.sweep_recoverable_obligations",
        coordination_repository_sweep_recoverable_obligations
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.sweep_failed_obligations_for_runtime",
        coordination_repository_sweep_failed_obligations_for_runtime
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.get_compression_lock_holder",
        coordination_repository_get_compression_lock_holder
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.turn_lease_expires_at",
        coordination_repository_turn_lease_expires_at
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_active_turn_lease_ids",
        coordination_repository_list_active_turn_lease_ids
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_unexpired_turn_lease_holders",
        coordination_repository_list_unexpired_turn_lease_holders
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_active_delegation_owners",
        coordination_repository_list_active_delegation_owners
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.get_handoff",
        coordination_repository_get_handoff
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_pending_handoffs",
        coordination_repository_list_pending_handoffs
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.has_pending_handoffs",
        coordination_repository_has_pending_handoffs
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.get_delegation",
        coordination_repository_get_delegation
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_finished_delegations",
        coordination_repository_list_finished_delegations
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_owned_failed_obligations",
        coordination_repository_list_owned_failed_obligations
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_inflight_delegations",
        coordination_repository_list_inflight_delegations
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.has_replayable_completions",
        coordination_repository_has_replayable_completions
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_orphan_completion_owners",
        coordination_repository_list_orphan_completion_owners
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_orphan_completions",
        coordination_repository_list_orphan_completions
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_orphan_completion_offers",
        coordination_repository_list_orphan_completion_offers
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.get_admitted_completion",
        coordination_repository_get_admitted_completion
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_obligation_owners",
        coordination_repository_list_obligation_owners
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_runtime_retry_candidates",
        coordination_repository_list_runtime_retry_candidates
    ),
    code!(
        "persistence.authority.coordination:CoordinationRepository.list_pending_obligation_sessions",
        coordination_repository_list_pending_obligation_sessions
    ),
];
