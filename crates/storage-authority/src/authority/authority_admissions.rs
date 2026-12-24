//! `persistence.authority.admissions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.authority.admissions:AdmissionRecord.__post_init__`
fn admission_record_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([
                this.clone(),
                text("intent"),
                call(
                    world,
                    "persistence.authority.admissions:AdmissionIntent",
                    Args::new([world.get(&this, "intent").await?]),
                )
                .await?,
            ]),
        )
        .await?;
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([
                this.clone(),
                text("status"),
                call(
                    world,
                    "persistence.authority.admissions:AdmissionStatus",
                    Args::new([world.get(&this, "status").await?]),
                )
                .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.authority.admissions:wait_values`
fn wait_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let first_observed_at = locals.take("first_observed_at");
        let deadline_at = locals.take("deadline_at");
        let math = world.look_up("math").await?;
        let times = Val::tuple([first_observed_at.clone(), deadline_at.clone()]);
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &times).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let v = thing_4;
                if (!contains(
                    world,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                    &call(world, "builtins:type", Args::new([v.clone()])).await?,
                )
                .await?)
                    || !(world
                        .is_true(
                            &world
                                .call(&math, "isfinite", Args::new([v.clone()]))
                                .await?,
                        )
                        .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } || (ordered(
            world,
            &deadline_at,
            &first_observed_at,
            std::cmp::Ordering::is_lt,
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.authority.admissions:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:float",
                Args::new([first_observed_at.clone()]),
            )
            .await?,
            call(world, "builtins:float", Args::new([deadline_at.clone()])).await?,
        ]))
    })
}

/// `persistence.authority.admissions:merged_wait`
fn merged_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let held = locals.take("held");
        let epoch = locals.take("epoch");
        let generation = locals.take("generation");
        let mut first = locals.take("first");
        let mut deadline = locals.take("deadline");
        if !held.is_none()
            && (equal(
                world,
                &world.call(&held, "get", Args::new([text("epoch")])).await?,
                &epoch,
            )
            .await?)
            && (equal(
                world,
                &world
                    .call(&held, "get", Args::new([text("generation")]))
                    .await?,
                &generation,
            )
            .await?)
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            first.clone(),
                            item(world, &held, &text("first_observed_at")).await?,
                        ]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            deadline.clone(),
                            item(world, &held, &text("deadline_at")).await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
            first = part_1;
            deadline = part_2;
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("epoch"), epoch.clone());
            new_3.put(text("generation"), generation.clone());
            new_3.put(
                text("reason"),
                world
                    .look_up("persistence.authority.admissions:WAIT_ROUTE_UNREACHABLE")
                    .await?,
            );
            new_3.put(text("first_observed_at"), first.clone());
            new_3.put(text("deadline_at"), deadline.clone());
            new_3.done()
        })
    })
}

/// `persistence.authority.admissions:wait_view`
fn wait_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let admission_id = locals.take("admission_id");
        let held = locals.take("held");
        let status = locals.take("status");
        let owner_epoch = locals.take("owner_epoch");
        let generation = locals.take("generation");
        if held.is_none()
            || (!equal(
                world,
                &owner_epoch,
                &world.call(&held, "get", Args::new([text("epoch")])).await?,
            )
            .await?)
            || (!equal(
                world,
                &generation,
                &world
                    .call(&held, "get", Args::new([text("generation")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if !contains(
            world,
            &Val::tuple([text("started"), text("unknown")]),
            &status,
        )
        .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.authority.admissions:AdmissionWait",
            Args::default()
                .with("admission_id", admission_id.clone())
                .with("owner_epoch", item(world, &held, &text("epoch")).await?)
                .with("generation", item(world, &held, &text("generation")).await?)
                .with("reason", item(world, &held, &text("reason")).await?)
                .with(
                    "first_observed_at",
                    item(world, &held, &text("first_observed_at")).await?,
                )
                .with(
                    "deadline_at",
                    item(world, &held, &text("deadline_at")).await?,
                )
                .with("claim_status", status.clone()),
        )
        .await
    })
}

/// `persistence.authority.admissions:GateRefusal.refusal`
fn gate_refusal_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.authority.admissions:AuthorityRefusal",
            Args::new([world.get(&this, "reason").await?])
                .with("field", world.get(&this, "field").await?)
                .with("detail", world.get(&this, "detail").await?),
        )
        .await
    })
}

/// `persistence.authority.admissions:check_batch`
fn check_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let head = locals.take("head");
        let mut batch = locals.take("batch");
        batch = call(world, "builtins:tuple", Args::new([batch.clone()])).await?;
        if world.is_true(&batch).await?
            && (!(world
                .is_instance(&head, &world.name("builtins:str")?)
                .await?)
                || !world.is_true(&head).await?
                || (contains(world, &batch, &head).await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([call(world, "builtins:set", Args::new([batch.clone()])).await?]),
                    )
                    .await?,
                    &call(world, "builtins:len", Args::new([batch.clone()])).await?,
                )
                .await?)
                || {
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &batch).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let item_ = thing_4;
                        if !(world
                            .is_instance(&item_, &world.name("builtins:str")?)
                            .await?)
                            || !world.is_true(&item_).await?
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.authority.admissions:AuthorityRefusal",
                    Args::new([text("invalid_params")]).with("field", text("batch")),
                )
                .await?,
            )
            .await);
        }
        Ok(batch.clone())
    })
}

/// `persistence.authority.admissions:check_return_batch`
fn check_return_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let members = locals.take("members");
        let batch = locals.take("batch");
        if !equal(
            world,
            &call(world, "builtins:set", Args::new([members.clone()])).await?,
            &call(
                world,
                "builtins:set",
                Args::new([{
                    let first_1 = batch.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                }]),
            )
            .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.authority.admissions:AuthorityRefusal",
                    Args::new([text("invalid_params")]).with("field", text("batch")),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.admissions:raise_gate`
fn raise_gate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gate = locals.take("gate");
        let mut decided = Val::None;
        if world
            .is_instance(
                &gate,
                &world
                    .look_up("persistence.authority.admissions:GateRefusal")
                    .await?,
            )
            .await?
        {
            decided = gate.clone();
        } else if world
            .is_true(&call(world, "builtins:callable", Args::new([gate.clone()])).await?)
            .await?
        {
            decided = world.call(&gate, "__call__", Args::default()).await?;
        } else {
            decided = Val::None;
        }
        if !decided.is_none() {
            return Err(raised(
                world,
                &world.call(&decided, "refusal", Args::default()).await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.admissions:RetryRewriteRefused.__init__`
fn retry_rewrite_refused_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let message = locals.take("message");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("persistence.authority.admissions:RetryRewriteRefused"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([text("transcript"), session_id.clone()]),
            )
            .await?;
        world
            .set(&this, "args", Val::tuple([message.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.authority.admissions:RetryRewriteRefused.__str__`
fn retry_rewrite_refused_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:str",
            Args::new([item(world, &world.get(&this, "args").await?, &Val::Int(0)).await?]),
        )
        .await
    })
}

/// `persistence.authority.admissions:steer_replayed`
fn steer_replayed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let status = if world
            .is_instance(
                &row,
                &world
                    .look_up("persistence.authority.admissions:Mapping")
                    .await?,
            )
            .await?
        {
            item(world, &row, &text("status")).await?
        } else {
            world.get(&row, "status").await?
        };
        let outcome = if world
            .is_instance(
                &row,
                &world
                    .look_up("persistence.authority.admissions:Mapping")
                    .await?,
            )
            .await?
        {
            item(world, &row, &text("outcome")).await?
        } else {
            world.get(&row, "outcome").await?
        };
        Ok(Val::Bool(
            (equal(world, &status, &text("terminal")).await?)
                && (contains(
                    world,
                    &Val::tuple([
                        world
                            .look_up("persistence.authority.admissions:STEERING")
                            .await?,
                        text("steered"),
                    ]),
                    &outcome,
                )
                .await?),
        ))
    })
}

/// `persistence.authority.admissions:AdmissionRepository.admit`
fn admission_repository_admit(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.claim`
fn admission_repository_claim(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.return_claim`
fn admission_repository_return_claim(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.settle`
fn admission_repository_settle(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.cancel`
fn admission_repository_cancel(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.hold_queue`
fn admission_repository_hold_queue(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.release_queue_hold`
fn admission_repository_release_queue_hold(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.steer`
fn admission_repository_steer(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.revert_steer`
fn admission_repository_revert_steer(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.mark_unknown`
fn admission_repository_mark_unknown(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.rehome_queued`
fn admission_repository_rehome_queued(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.retarget_local_automation`
fn admission_repository_retarget_local_automation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.recover`
fn admission_repository_recover(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.resolve_unknown`
fn admission_repository_resolve_unknown(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.record_wait`
fn admission_repository_record_wait(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.clear_wait`
fn admission_repository_clear_wait(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.compact_api_payloads`
fn admission_repository_compact_api_payloads(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.unheld_media`
fn admission_repository_unheld_media(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.record_retired_media`
fn admission_repository_record_retired_media(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.drop_retired_candidates`
fn admission_repository_drop_retired_candidates(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.find`
fn admission_repository_find(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.match`
fn admission_repository_match(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.list`
fn admission_repository_list(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.get`
fn admission_repository_get(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.queue_hold`
fn admission_repository_queue_hold(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.latest_admission`
fn admission_repository_latest_admission(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.settled_result`
fn admission_repository_settled_result(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.wait`
fn admission_repository_wait(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.retired_replay`
fn admission_repository_retired_replay(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.pending_targets`
fn admission_repository_pending_targets(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.list_unknown`
fn admission_repository_list_unknown(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.has_pending`
fn admission_repository_has_pending(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.ledger_busy`
fn admission_repository_ledger_busy(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.webhook_ingress_payloads`
fn admission_repository_webhook_ingress_payloads(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.unfinalized_webhook_admissions`
fn admission_repository_unfinalized_webhook_admissions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.terminal_ids`
fn admission_repository_terminal_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.api_compaction_candidates`
fn admission_repository_api_compaction_candidates(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.history_mentions`
fn admission_repository_history_mentions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.settled_media`
fn admission_repository_settled_media(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.admissions:AdmissionRepository.retired_candidates`
fn admission_repository_retired_candidates(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.authority.admissions:AdmissionRecord.__post_init__",
        admission_record_post_init
    ),
    code!("persistence.authority.admissions:wait_values", wait_values),
    code!("persistence.authority.admissions:merged_wait", merged_wait),
    code!("persistence.authority.admissions:wait_view", wait_view),
    code!(
        "persistence.authority.admissions:GateRefusal.refusal",
        gate_refusal_refusal
    ),
    code!("persistence.authority.admissions:check_batch", check_batch),
    code!(
        "persistence.authority.admissions:check_return_batch",
        check_return_batch
    ),
    code!("persistence.authority.admissions:raise_gate", raise_gate),
    code!(
        "persistence.authority.admissions:RetryRewriteRefused.__init__",
        retry_rewrite_refused_init
    ),
    code!(
        "persistence.authority.admissions:RetryRewriteRefused.__str__",
        retry_rewrite_refused_str
    ),
    code!(
        "persistence.authority.admissions:steer_replayed",
        steer_replayed
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.admit",
        admission_repository_admit
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.claim",
        admission_repository_claim
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.return_claim",
        admission_repository_return_claim
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.settle",
        admission_repository_settle
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.cancel",
        admission_repository_cancel
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.hold_queue",
        admission_repository_hold_queue
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.release_queue_hold",
        admission_repository_release_queue_hold
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.steer",
        admission_repository_steer
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.revert_steer",
        admission_repository_revert_steer
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.mark_unknown",
        admission_repository_mark_unknown
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.rehome_queued",
        admission_repository_rehome_queued
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.retarget_local_automation",
        admission_repository_retarget_local_automation
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.recover",
        admission_repository_recover
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.resolve_unknown",
        admission_repository_resolve_unknown
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.record_wait",
        admission_repository_record_wait
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.clear_wait",
        admission_repository_clear_wait
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.compact_api_payloads",
        admission_repository_compact_api_payloads
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.unheld_media",
        admission_repository_unheld_media
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.record_retired_media",
        admission_repository_record_retired_media
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.drop_retired_candidates",
        admission_repository_drop_retired_candidates
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.find",
        admission_repository_find
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.match",
        admission_repository_match
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.list",
        admission_repository_list
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.get",
        admission_repository_get
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.queue_hold",
        admission_repository_queue_hold
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.latest_admission",
        admission_repository_latest_admission
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.settled_result",
        admission_repository_settled_result
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.wait",
        admission_repository_wait
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.retired_replay",
        admission_repository_retired_replay
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.pending_targets",
        admission_repository_pending_targets
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.list_unknown",
        admission_repository_list_unknown
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.has_pending",
        admission_repository_has_pending
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.ledger_busy",
        admission_repository_ledger_busy
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.webhook_ingress_payloads",
        admission_repository_webhook_ingress_payloads
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.unfinalized_webhook_admissions",
        admission_repository_unfinalized_webhook_admissions
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.terminal_ids",
        admission_repository_terminal_ids
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.api_compaction_candidates",
        admission_repository_api_compaction_candidates
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.history_mentions",
        admission_repository_history_mentions
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.settled_media",
        admission_repository_settled_media
    ),
    code!(
        "persistence.authority.admissions:AdmissionRepository.retired_candidates",
        admission_repository_retired_candidates
    ),
];
