//! `persistence.workers.delegations` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.workers.delegations:delegation_payload`
fn delegation_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(
                &value,
                &world
                    .look_up("persistence.workers.delegations:WorkerDelegationPayload")
                    .await?,
            )
            .await?
        {
            return world.get(&value, "payload").await;
        }
        if world
            .is_instance(
                &value,
                &world
                    .look_up("persistence.workers.delegations:WorkerDelegationCompletion")
                    .await?,
            )
            .await?
            && (equal(
                world,
                &world.get(&value, "delivery").await?,
                &text("pending"),
            )
            .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("event"), world.get(&value, "event").await?);
                new_1.put(text("result"), world.get(&value, "result").await?);
                new_1.done()
            });
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.workers.delegations:is_dataclass",
                    Args::new([value.clone()]),
                )
                .await?,
            )
            .await?
        {
            let payload = {
                let new_2 = NewDict::default();
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.workers.delegations:fields",
                        Args::new([value.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let field = thing_4;
                    new_2.put(
                        world.get(&field, "name").await?,
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([value.clone(), world.get(&field, "name").await?]),
                        )
                        .await?,
                    );
                }
                new_2.done()
            };
            if world
                .is_instance(
                    &value,
                    &world
                        .look_up("persistence.workers.delegations:WorkerDelegationDispatch")
                        .await?,
                )
                .await?
            {
                let mut each_5 = Each::of(
                    world,
                    &world
                        .look_up("persistence.workers.delegations:_OPTIONAL_DISPATCH_KEYS")
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let key = thing_6;
                    if item(world, &payload, &key).await?.is_none() {
                        remove_item(world, &payload, &key).await?;
                    }
                }
            }
            return Ok(payload.clone());
        }
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("delegation_id"), value.clone());
            new_7.done()
        })
    })
}

/// `persistence.workers.delegations:_validate_split`
fn validate_split(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let units = locals.take("units");
        let shared = locals.take("shared");
        let goals = world
            .call(&shared, "get", Args::new([text("goals")]))
            .await?;
        if !(world
            .is_instance(&goals, &world.name("builtins:list")?)
            .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([units.clone()])).await?,
                &call(world, "builtins:len", Args::new([goals.clone()])).await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.workers.delegations:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut index = Val::None;
        let mut each_1 =
            Each::of(world, &world.call(&units, "values", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let task = thing_2;
            let indexes = world
                .call(&task, "get", Args::new([text("task_indexes")]))
                .await?;
            if !(world
                .is_instance(&indexes, &world.name("builtins:list")?)
                .await?)
                || !world.is_true(&indexes).await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.workers.delegations:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            let mut each_3 = Each::of(world, &indexes).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                index = thing_4;
                if (!is_same(
                    &call(world, "builtins:type", Args::new([index.clone()])).await?,
                    &world.name("builtins:int")?,
                )) || !('compare: {
                    let side_7 = Val::Int(0);
                    let side_5 = index.clone();
                    if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_6 = call(world, "builtins:len", Args::new([goals.clone()])).await?;
                    if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    true
                }) || (contains(world, &seen, &index).await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "persistence.workers.delegations:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                    )
                    .await);
                }
                world.call(&seen, "add", Args::new([index.clone()])).await?;
            }
        }
        if ordered(
            world,
            &op(
                world,
                Op::Mul,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([units.clone()])).await?,
                    &Val::Int(1),
                )
                .await?,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(world, "json:dumps", Args::new([shared.clone()])).await?]),
                )
                .await?,
            )
            .await?,
            &world
                .look_up("persistence.workers.delegations:RECEIPT_PAYLOAD_MAX_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.workers.delegations:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.workers.delegations:dispatch_units`
fn dispatch_units(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let required = set(world, {
            let mut all_1 = Vec::new();
            all_1.push(text("delegation_id"));
            all_1.push(text("task"));
            all_1.push(text("dispatched_at"));
            all_1.extend(
                world
                    .items(
                        &world
                            .look_up("persistence.workers.delegations:DELEGATION_ROUTE_KEYS")
                            .await?,
                    )
                    .await?,
            );
            all_1
        })
        .await?;
        if !(world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                    &world
                        .look_up("persistence.workers.delegations:_OPTIONAL_DISPATCH_KEYS")
                        .await?,
                )
                .await?,
                &required,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.workers.delegations:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if !matches!(
            world
                .call(
                    &payload,
                    "get",
                    Args::new([text("refusal_receipt"), Val::Bool(true)])
                )
                .await?,
            Val::Bool(true)
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.workers.delegations:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let siblings = world
            .call(&payload, "get", Args::new([text("siblings"), list(vec![])]))
            .await?;
        if !(world
            .is_instance(&siblings, &world.name("builtins:list")?)
            .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([siblings.clone()])).await?,
                &world
                    .look_up("persistence.workers.delegations:DELEGATION_MAX_DURABLE_PENDING")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.workers.delegations:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let units = NewDict::default().done();
        let first = {
            let new_2 = NewDict::default();
            new_2.put(
                text("delegation_id"),
                item(world, &payload, &text("delegation_id")).await?,
            );
            new_2.put(text("task"), item(world, &payload, &text("task")).await?);
            new_2.done()
        };
        let mut shared = NewDict::default().done();
        let mut each_3 = Each::of(
            world,
            &Val::tuple({
                let mut all_5 = Vec::new();
                all_5.push(first.clone());
                all_5.extend(world.items(&siblings).await?);
                all_5
            }),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let unit = thing_4;
            if !(world
                .is_instance(&unit, &world.name("builtins:dict")?)
                .await?)
                || (!equal(
                    world,
                    &call(world, "builtins:set", Args::new([unit.clone()])).await?,
                    &set(world, vec![text("delegation_id"), text("task")]).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.workers.delegations:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            let [part_6, part_7] = unpack(
                world,
                &Val::tuple([
                    item(world, &unit, &text("delegation_id")).await?,
                    item(world, &unit, &text("task")).await?,
                ]),
            )
            .await?;
            let did = part_6;
            let task = part_7;
            if !(world
                .is_instance(&did, &world.name("builtins:str")?)
                .await?)
                || !world.is_true(&did).await?
                || (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([did.clone()])).await?,
                    &Val::Int(512),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                || !(world
                    .is_instance(&task, &world.name("builtins:dict")?)
                    .await?)
                || world
                    .is_true(
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:set", Args::new([task.clone()])).await?,
                            &world
                                .look_up("persistence.workers.delegations:DELEGATION_TASK_KEYS")
                                .await?,
                        )
                        .await?,
                    )
                    .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.workers.delegations:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            if contains(world, &units, &did).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.workers.delegations:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            if is_same(&unit, &first) {
                shared = {
                    let new_8 = NewDict::default();
                    let mut each_9 = Each::of(
                        world,
                        &world
                            .look_up("persistence.workers.delegations:SHARED_DISPATCH_KEYS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let key = thing_10;
                        if !(contains(world, &task, &key).await?) {
                            continue;
                        }
                        new_8.put(key.clone(), item(world, &task, &key).await?);
                    }
                    new_8.done()
                };
            } else if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("persistence.workers.delegations:SHARED_DISPATCH_KEYS")
                                .await?,
                            "intersection",
                            Args::new([task.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.workers.delegations:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            put_item(
                world,
                &units,
                &did,
                op(world, Op::Or, &shared, &task).await?,
            )
            .await?;
        }
        if world.is_true(&siblings).await? {
            call(
                world,
                "persistence.workers.delegations:_validate_split",
                Args::new([units.clone(), shared.clone()]),
            )
            .await?;
        }
        Ok(units.clone())
    })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.dispatch_delegation`
fn worker_delegation_ledger_dispatch_delegation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.complete_delegation`
fn worker_delegation_ledger_complete_delegation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.record_delegation_child`
fn worker_delegation_ledger_record_delegation_child(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.read_delegation`
fn worker_delegation_ledger_read_delegation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.claim_delegation_delivery`
fn worker_delegation_ledger_claim_delegation_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.ack_delegation_delivery`
fn worker_delegation_ledger_ack_delegation_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.drop_delegation_delivery`
fn worker_delegation_ledger_drop_delegation_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.defer_delegation_delivery`
fn worker_delegation_ledger_defer_delegation_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.release_delegation_delivery`
fn worker_delegation_ledger_release_delegation_delivery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.withdraw_delegation`
fn worker_delegation_ledger_withdraw_delegation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.delegations:WorkerDelegationLedger.pending_delegation_event`
fn worker_delegation_ledger_pending_delegation_event(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.workers.delegations:delegation_payload",
        delegation_payload
    ),
    code!(
        "persistence.workers.delegations:_validate_split",
        validate_split
    ),
    code!(
        "persistence.workers.delegations:dispatch_units",
        dispatch_units
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.dispatch_delegation",
        worker_delegation_ledger_dispatch_delegation
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.complete_delegation",
        worker_delegation_ledger_complete_delegation
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.record_delegation_child",
        worker_delegation_ledger_record_delegation_child
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.read_delegation",
        worker_delegation_ledger_read_delegation
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.claim_delegation_delivery",
        worker_delegation_ledger_claim_delegation_delivery
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.ack_delegation_delivery",
        worker_delegation_ledger_ack_delegation_delivery
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.drop_delegation_delivery",
        worker_delegation_ledger_drop_delegation_delivery
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.defer_delegation_delivery",
        worker_delegation_ledger_defer_delegation_delivery
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.release_delegation_delivery",
        worker_delegation_ledger_release_delegation_delivery
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.withdraw_delegation",
        worker_delegation_ledger_withdraw_delegation
    ),
    code!(
        "persistence.workers.delegations:WorkerDelegationLedger.pending_delegation_event",
        worker_delegation_ledger_pending_delegation_event
    ),
];
