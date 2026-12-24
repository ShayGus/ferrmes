//! `persistence.sqlite.authority.coordination` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority.coordination:_require_settled`
fn require_settled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let sessioncompressioninprogresserror = world
            .look_up("persistence.sqlite._state.errors:SessionCompressionInProgressError")
            .await?;
        let sessionturnleaselosterror = world
            .look_up("persistence.sqlite._state.errors:SessionTurnLeaseLostError")
            .await?;
        let runtime_lineage = world
            .look_up("persistence.sqlite.workers._runtime_workers:runtime_lineage")
            .await?;
        let require_idle = world
            .look_up("persistence.sqlite.authority._runtime_guards:require_idle")
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &require_idle,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        call(
                            world,
                            "builtins:sorted",
                            Args::new([world
                                .call(
                                    &runtime_lineage,
                                    "__call__",
                                    Args::new([conn.clone(), session_id.clone()]),
                                )
                                .await?]),
                        )
                        .await?,
                    ]),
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
                    sessionturnleaselosterror.clone(),
                    sessioncompressioninprogresserror.clone(),
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.authority.coordination:HandoffUnsettled",
                            Args::new([text("session_busy")]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &world
                    .look_up("persistence.sqlite.authority.coordination:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if !contains(
                        world,
                        &Val::tuple([text("session_busy"), text("unknown_execution")]),
                        &world.get(&exc, "reason").await?,
                    )
                    .await?
                    {
                        return Err(error_2.clone());
                    }
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.authority.coordination:HandoffUnsettled",
                            Args::new([world.get(&exc, "reason").await?]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:_claim_lease_row`
fn claim_lease_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let key_col = locals.take("key_col");
        let key = locals.take("key");
        let holder = locals.take("holder");
        let now = locals.take("now");
        let expires_at = locals.take("expires_at");
        let stale = locals.take("stale");
        let mut reclaimed_holder = Val::None;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str("SELECT holder, expires_at FROM ");
                                shown_1 += &shown(world, &table, ' ', "").await?;
                                shown_1.push_str(" WHERE ");
                                shown_1 += &shown(world, &key_col, ' ', "").await?;
                                shown_1.push_str(" = ?");
                                Val::from(shown_1)
                            },
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !row.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &stale,
                            "__call__",
                            Args::new([
                                item(world, &row, &text("holder")).await?,
                                item(world, &row, &text("expires_at")).await?,
                            ]),
                        )
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("DELETE FROM ");
                            shown_2 += &shown(world, &table, ' ', "").await?;
                            shown_2.push_str(" WHERE ");
                            shown_2 += &shown(world, &key_col, ' ', "").await?;
                            shown_2.push_str(" = ? AND holder = ?");
                            Val::from(shown_2)
                        },
                        Val::tuple([key.clone(), item(world, &row, &text("holder")).await?]),
                    ]),
                )
                .await?;
            reclaimed_holder = item(world, &row, &text("holder")).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str("INSERT OR IGNORE INTO ");
                        shown_3 += &shown(world, &table, ' ', "").await?;
                        shown_3.push_str(" (");
                        shown_3 += &shown(world, &key_col, ' ', "").await?;
                        shown_3.push_str(", holder, acquired_at, expires_at) VALUES (?, ?, ?, ?)");
                        Val::from(shown_3)
                    },
                    Val::tuple([key.clone(), holder.clone(), now.clone(), expires_at.clone()]),
                ]),
            )
            .await?;
        let owner = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("SELECT holder FROM ");
                                shown_4 += &shown(world, &table, ' ', "").await?;
                                shown_4.push_str(" WHERE ");
                                shown_4 += &shown(world, &key_col, ' ', "").await?;
                                shown_4.push_str(" = ?");
                                Val::from(shown_4)
                            },
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(Val::tuple([
            Val::Bool(
                !owner.is_none()
                    && (equal(world, &item(world, &owner, &text("holder")).await?, &holder)
                        .await?),
            ),
            reclaimed_holder.clone(),
        ]))
    })
}

/// `persistence.sqlite.authority.coordination:reserve_report_slot`
fn reserve_report_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let delegation_ids = locals.take("delegation_ids");
        let ids = call(world, "builtins:list", Args::new([delegation_ids.clone()])).await?;
        let outstanding = item(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT COUNT(*) FROM async_delegations WHERE delivery_state='pending' AND delegation_id NOT IN (");
shown_1 += &shown(world, &world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([ids.clone()])).await?).await?])).await?, ' ', "").await?;
shown_1.push_str(")");
Val::from(shown_1) }, ids.clone()])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?;
        if ordered(
            world,
            &op(
                world,
                Op::Add,
                &outstanding,
                &call(world, "builtins:len", Args::new([ids.clone()])).await?,
            )
            .await?,
            &world
                .get(
                    &world
                        .look_up("persistence.sqlite.authority.coordination:coordination_spec")
                        .await?,
                    "DELEGATION_MAX_DURABLE_PENDING",
                )
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority.coordination:AuthorityRefusal",
                    Args::new([text("delegation_capacity")])
                        .with("field", text("outstanding_reports"))
                        .with("detail", {
                            let mut shown_2 = String::new();
                            shown_2 += &shown(world, &outstanding, ' ', "").await?;
                            shown_2.push_str(" child reports are still owed");
                            Val::from(shown_2)
                        }),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:_completion_payload`
fn completion_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let delegation_id = locals.take("delegation_id");
        let mut event = locals.take("event");
        let mut result = locals.take("result");
        let mut delivery = locals.take("delivery");
        let cancelled_error = locals.take("cancelled_error");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT delivery_state FROM async_delegations WHERE delegation_id=?"), Val::tuple([delegation_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if world.is_true(&row).await?
            && (equal(
                world,
                &item(world, &row, &Val::Int(0)).await?,
                &world
                    .get(
                        &world
                            .look_up("persistence.sqlite.authority.coordination:DeliveryState")
                            .await?,
                        "DROPPED",
                    )
                    .await?,
            )
            .await?)
        {
            delivery = world
                .get(
                    &world
                        .look_up("persistence.sqlite.authority.coordination:DeliveryState")
                        .await?,
                    "DROPPED",
                )
                .await?;
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority.coordination:cancelled_delegation_payload",
                    Args::new([event.clone(), result.clone(), cancelled_error.clone()]),
                )
                .await?,
            )
            .await?;
            event = part_1;
            result = part_2;
        }
        Ok(Val::tuple([
            call(world, "json:dumps", Args::new([event.clone()])).await?,
            call(world, "json:dumps", Args::new([result.clone()])).await?,
            delivery.clone(),
        ]))
    })
}

/// `persistence.sqlite.authority.coordination:_startup_replay_params`
fn startup_replay_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = locals.take("now");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("stale_before"), op(world, Op::Sub, &now, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_CLAIM_STALE_SECONDS").await?).await?);
            new_1.put(text("now"), now.clone());
            new_1.put(text("max_age"), world.look_up("persistence.sqlite.authority.coordination:DELEGATION_REPLAY_MAX_AGE_SECONDS").await?);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.authority.coordination:_replay_pending`
fn replay_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let rows = locals.take("rows");
        let now = locals.take("now");
        let offered = list(vec![]);
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let delegation_id = part_3;
            let payload = part_4;
            let completed_at = part_5;
            let dispatched_at = part_6;
            let age_basis = {
                let first_7 = completed_at.clone();
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    dispatched_at.clone()
                }
            };
            if world.is_true(&age_basis).await? && (ordered(world, &op(world, Op::Sub, &now, &age_basis).await?, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_REPLAY_MAX_AGE_SECONDS").await?, std::cmp::Ordering::is_gt).await?) {
world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET delivery_state='dropped',\n                          delivery_claim=NULL, delivery_claimed_at=NULL,\n                          updated_at=?\n                   WHERE delegation_id=? AND delivery_state='pending'"), Val::tuple([now.clone(), delegation_id.clone()])])).await?;
world.call(&world.look_up("persistence.sqlite.authority.coordination:_delegation_logger").await?, "warning", Args::new([text("Async delegation %s: pending completion is %.1fh old (cap %.1fh); terminally dropping the replay (result remains queryable)."), delegation_id.clone(), op(world, Op::Div, &op(world, Op::Sub, &now, &age_basis).await?, &Val::Float(3600.0)).await?, op(world, Op::Div, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_REPLAY_MAX_AGE_SECONDS").await?, &Val::Float(3600.0)).await?])).await?;
continue;
}
            world
                .call(
                    &offered,
                    "append",
                    Args::new([call(
                        world,
                        "persistence.sqlite.authority.coordination:PendingCompletion",
                        Args::default()
                            .with(
                                "delegation_id",
                                call(
                                    world,
                                    "persistence.sqlite.authority.coordination:DelegationId",
                                    Args::new([delegation_id.clone()]),
                                )
                                .await?,
                            )
                            .with(
                                "event",
                                call(world, "json:loads", Args::new([payload.clone()])).await?,
                            )
                            .with("completed_at", completed_at.clone())
                            .with("dispatched_at", dispatched_at.clone()),
                    )
                    .await?]),
                )
                .await?;
        }
        call(world, "builtins:tuple", Args::new([offered.clone()])).await
    })
}

/// `persistence.sqlite.authority.coordination:_past_replay_age`
fn past_replay_age(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = locals.take("now");
        let completed_at = locals.take("completed_at");
        let dispatched_at = locals.take("dispatched_at");
        let age_basis = {
            let first_1 = completed_at.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                dispatched_at.clone()
            }
        };
        Ok({
            let first_2 = call(world, "builtins:bool", Args::new([age_basis.clone()])).await?;
            if world.is_true(&first_2).await? {
                Val::Bool(ordered(world, &op(world, Op::Sub, &now, &age_basis).await?, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_REPLAY_MAX_AGE_SECONDS").await?, std::cmp::Ordering::is_gt).await?)
            } else {
                first_2
            }
        })
    })
}

/// `persistence.sqlite.authority.coordination:_json_object`
fn json_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut value = Val::None;
        let mut done_1 = block(async {
            value = if world.is_true(&raw).await? {
                call(world, "json:loads", Args::new([raw.clone()])).await?
            } else {
                NewDict::default().done()
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?
            {
                value.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `persistence.sqlite.authority.coordination:_exhausted_warning`
fn exhausted_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let delegation_id = locals.take("delegation_id");
        world.call(&world.look_up("persistence.sqlite.authority.coordination:_delegation_logger").await?, "warning", Args::new([text("Async delegation %s exhausted its %d delivery attempts; marking terminally dropped (result remains queryable)."), delegation_id.clone(), world.look_up("persistence.sqlite.authority.coordination:DELEGATION_MAX_DELIVERY_ATTEMPTS").await?])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:_claim_pending_delivery`
fn claim_pending_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let delegation_id = locals.take("delegation_id");
        let claim_id = locals.take("claim_id");
        let attempts = locals.take("attempts");
        let now = locals.take("now");
        let spent = Val::Bool(ordered(world, &attempts, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_MAX_DELIVERY_ATTEMPTS").await?, std::cmp::Ordering::is_ge).await?);
        let mut values = Val::None;
        if world.is_true(&spent).await? {
            values = Val::tuple([
                world
                    .get(
                        &world
                            .look_up("persistence.sqlite.authority.coordination:DeliveryState")
                            .await?,
                        "DROPPED",
                    )
                    .await?,
                Val::None,
                Val::None,
                attempts.clone(),
            ]);
        } else {
            values = Val::tuple([
                world
                    .get(
                        &world
                            .look_up("persistence.sqlite.authority.coordination:DeliveryState")
                            .await?,
                        "PENDING",
                    )
                    .await?,
                claim_id.clone(),
                now.clone(),
                op(world, Op::Add, &attempts, &Val::Int(1)).await?,
            ]);
        }
        let changed = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET delivery_state=?, delivery_claim=?,\n                  delivery_claimed_at=?, delivery_attempts=?, updated_at=?\n           WHERE delegation_id=? AND delivery_state='pending'\n             AND (delivery_claim IS NULL OR delivery_claimed_at < ?)"), Val::tuple({ let mut all_1 = Vec::new();
all_1.extend(world.items(&values).await?);
all_1.push(now.clone());
all_1.push(delegation_id.clone());
all_1.push(op(world, Op::Sub, &now, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_CLAIM_STALE_SECONDS").await?).await?);
all_1 })])).await?, "rowcount").await?;
        if world.is_true(&changed).await? && world.is_true(&spent).await? {
            call(
                world,
                "persistence.sqlite.authority.coordination:_exhausted_warning",
                Args::new([delegation_id.clone()]),
            )
            .await?;
        }
        Ok(Val::Bool(
            (equal(world, &changed, &Val::Int(1)).await?) && !world.is_true(&spent).await?,
        ))
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.__init__`
fn sqlite_coordination_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._ledger_write`
fn sqlite_coordination_repository_ledger_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fn_ = locals.take("fn");
        world
            .call(
                &world
                    .call(
                        &world.get(&this, "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?,
                "_execute_write",
                Args::new([fn_.clone()]).with(
                    "patience_s",
                    world
                        .look_up("persistence.sqlite.authority.coordination:LEDGER_PATIENCE_S")
                        .await?,
                ),
            )
            .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._ledger_read`
fn sqlite_coordination_repository_ledger_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = locals.take("read");
        let scope_1 = world
            .call(
                &world
                    .call(
                        &world.get(&this, "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?,
                "_read_ctx_with_timeout",
                Args::new([world
                    .look_up("persistence.sqlite.authority.coordination:LEDGER_PATIENCE_S")
                    .await?]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                world
                    .call(&read, "__call__", Args::new([conn.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._ledger_probe_read`
fn sqlite_coordination_repository_ledger_probe_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = locals.take("read");
        let scope_1 = world
            .call(
                &world
                    .call(
                        &world.get(&this, "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?,
                "_read_ctx",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                world
                    .call(&read, "__call__", Args::new([conn.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._ledger_setup`
fn sqlite_coordination_repository_ledger_setup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let step = locals.take("step");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.coordination:_setup_done")
                        .await?,
                    "get",
                    Args::new([
                        holder.clone(),
                        Val::tuple([
                            Val::None,
                            call(world, "builtins:set", Args::default()).await?,
                        ]),
                    ]),
                )
                .await?,
        )
        .await?;
        let mut conn = part_1;
        let mut done = part_2;
        if (is_same(&conn, &world.get(&holder, "_conn").await?))
            && (contains(world, &done, &step).await?)
        {
            return Ok(Val::None);
        }
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &world
                .look_up("persistence.sqlite.authority.coordination:LEDGER_PATIENCE_S")
                .await?,
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.authority.coordination:_setup_lock")
                            .await?,
                        "acquire",
                        Args::default().with(
                            "timeout",
                            call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Float(0.0),
                                    op(
                                        world,
                                        Op::Sub,
                                        &deadline,
                                        &call(world, "time:monotonic", Args::default()).await?,
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        ),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority.coordination:StoreContention",
                    Args::new([text(
                        "database is locked (ledger setup waited past the ledgers' lock wait)",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let done_3 = block(async {
loop {
let mut done_4 = block(async {
let scope_5 = call(world, "persistence.sqlite.authority.coordination:translated", Args::default()).await?;
enter(world, &scope_5).await?;
let done_6 = block(async {
let scope_7 = call(world, "persistence.sqlite.authority.coordination:writer_mutex_until", Args::new([world.get(&holder, "_lock").await?, deadline.clone()]).with("db", holder.clone()).with("site", call(world, "persistence.sqlite.authority.coordination:write_site", Args::new([step.clone()])).await?)).await?;
enter(world, &scope_7).await?;
let done_8 = block(async {
world.call(&holder, "_raise_if_db_replaced", Args::default()).await?;
if world.get(&holder, "_conn").await?.is_none() {
world.call(&holder, "_reopen_after_close_locked", Args::default().with("context", text("write"))).await?;
}
let [part_9, part_10] = unpack(world, &world.call(&world.look_up("persistence.sqlite.authority.coordination:_setup_done").await?, "get", Args::new([holder.clone(), Val::tuple([Val::None, call(world, "builtins:set", Args::default()).await?])])).await?).await?;
conn = part_9;
done = part_10;
if !is_same(&conn, &world.get(&holder, "_conn").await?) {
let [part_11, part_12] = unpack(world, &Val::tuple([world.get(&holder, "_conn").await?, call(world, "builtins:set", Args::default()).await?])).await?;
conn = part_11;
done = part_12;
let new_13 = Val::tuple([conn.clone(), done.clone()]);
put_item(world, &world.look_up("persistence.sqlite.authority.coordination:_setup_done").await?, &holder, new_13).await?;
}
if !contains(world, &done, &step).await? {
world.call(&step, "__call__", Args::new([conn.clone()])).await?;
world.call(&done, "add", Args::new([step.clone()])).await?;
}
Ok(Flow::Next)
}).await;
leave(world, &scope_7, done_8).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_5, done_6).await?;
return Ok(Flow::Return(Val::None));
}).await;
if let Err(error_14) = &done_4 {
let error_14 = error_14.clone();
if takes(world, &error_14, &world.look_up("persistence.sqlite.authority.coordination:StoreContention").await?).await? {
done_4 = block(async {
if !(world.is_true(&world.call(&holder, "_sleep_before_write_retry", Args::new([deadline.clone(), world.look_up("persistence.sqlite.authority.coordination:LEDGER_PATIENCE_S").await?])).await?).await?) {
return Err(error_14.clone());
}
Ok(Flow::Next)
}).await;
}
}
match done_4? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
}
}).await;
        block(async {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.coordination:_setup_lock")
                        .await?,
                    "release",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._write_sql_logged`
fn sqlite_coordination_repository_write_sql_logged(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let op_ = locals.take("op");
        let session_id = locals.take("session_id");
        let sql = locals.take("sql");
        let params = locals.take("params");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.authority.coordination:translated",
                Args::default(),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                world
                    .call(
                        &world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        "_write_sql",
                        Args::new([sql.clone(), params.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world
                    .look_up("persistence.sqlite.authority.coordination:StoreReplaced")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Err(error_4.clone());
                })
                .await;
            } else if takes(
                world,
                &error_4,
                &world
                    .look_up("persistence.sqlite.authority.coordination:_LOCK_FAILURES")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.coordination:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("%s(%s) failed: %s"),
                                op_.clone(),
                                session_id.clone(),
                                exc.clone(),
                            ]),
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

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_compression_lock`
fn sqlite_coordination_repository_try_acquire_compression_lock(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let holder = locals.shared("holder");
        let ttl_seconds = locals.take("ttl_seconds");
        if !world.is_true(&session_id.get()).await? {
            return Ok(Val::Bool(false));
        }
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let expires_at = Shared::of(op(world, Op::Add, &now.get(), &ttl_seconds).await?);
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_compression_lock.<locals>._do", &[], sqlite_coordination_repository_try_acquire_compression_lock_do, vec![Param { name: "conn", kind: "", default: None }], &[("expires_at", &expires_at), ("holder", &holder), ("now", &now), ("session_id", &session_id)]);
        let mut acquired = Val::None;
        let mut reclaimed_holder = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.authority.coordination:translated",
                Args::default(),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let [part_4, part_5] = unpack(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            "_execute_write",
                            Args::new([do_.clone()]),
                        )
                        .await?,
                )
                .await?;
                acquired = part_4;
                reclaimed_holder = part_5;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &world
                    .look_up("persistence.sqlite.authority.coordination:StoreReplaced")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Err(error_6.clone());
                })
                .await;
            } else if takes(
                world,
                &error_6,
                &world
                    .look_up("persistence.sqlite.authority.coordination:_LOCK_FAILURES")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.coordination:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("try_acquire_compression_lock(%s) failed: %s"),
                                session_id.get(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&reclaimed_holder).await? {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.authority.coordination:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("Reclaimed stale compression lock for session=%s (holder=%s)"),
                        session_id.get(),
                        reclaimed_holder.clone(),
                    ]),
                )
                .await?;
        }
        call(world, "builtins:bool", Args::new([acquired.clone()])).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_compression_lock.<locals>._do`
fn sqlite_coordination_repository_try_acquire_compression_lock_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expires_at = locals.shared("expires_at");
        let holder = locals.shared("holder");
        let now = locals.shared("now");
        let session_id = locals.shared("session_id");
        call(world, "persistence.sqlite.authority.coordination:_claim_lease_row", Args::new([conn.clone(), text("compression_locks"), text("session_id"), session_id.get(), holder.get(), now.get(), expires_at.get(), world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_compression_lock.<locals>._do.<locals>.<lambda>", &[], sqlite_coordination_repository_try_acquire_compression_lock_do_lambda, vec![Param { name: "h", kind: "", default: None }, Param { name: "e", kind: "", default: None }], &[("now", &now)])])).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_compression_lock.<locals>._do.<locals>.<lambda>`
fn sqlite_coordination_repository_try_acquire_compression_lock_do_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let h = locals.take("h");
        let e = locals.take("e");
        let now = locals.shared("now");
        Ok({
            let first_1 =
                Val::Bool(ordered(world, &e, &now.get(), std::cmp::Ordering::is_lt).await?);
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite.authority.coordination:holder_process_is_dead",
                    Args::new([h.clone()]),
                )
                .await?
            }
        })
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.refresh_compression_lock`
fn sqlite_coordination_repository_refresh_compression_lock(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = locals.take("holder");
        let ttl_seconds = locals.take("ttl_seconds");
        if !world.is_true(&session_id).await? || !world.is_true(&holder).await? {
            return Ok(Val::Bool(false));
        }
        let expires_at = op(
            world,
            Op::Add,
            &call(world, "time:time", Args::default()).await?,
            &ttl_seconds,
        )
        .await?;
        let mut done_1 = block(async {
let scope_2 = call(world, "persistence.sqlite.authority.coordination:translated", Args::default()).await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
return Ok(Flow::Return(Val::Bool(ordered(world, &world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_write_rowcount", Args::new([text("UPDATE compression_locks SET expires_at = ? WHERE session_id = ? AND holder = ?"), Val::tuple([expires_at.clone(), session_id.clone(), holder.clone()])])).await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?)));
}).await;
match leave(world, &scope_2, done_3).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world
                    .look_up("persistence.sqlite.authority.coordination:StoreReplaced")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Err(error_4.clone());
                })
                .await;
            } else if takes(
                world,
                &error_4,
                &world
                    .look_up("persistence.sqlite.authority.coordination:_LOCK_FAILURES")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.coordination:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("refresh_compression_lock(%s) failed: %s"),
                                session_id.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_compression_lock`
fn sqlite_coordination_repository_release_compression_lock(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = locals.take("holder");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        world
            .call(
                &this,
                "_write_sql_logged",
                Args::new([
                    text("release_compression_lock"),
                    session_id.clone(),
                    text("DELETE FROM compression_locks WHERE session_id = ? AND holder = ?"),
                    Val::tuple([session_id.clone(), holder.clone()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_compression_lock_holder`
fn sqlite_coordination_repository_get_compression_lock_holder(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
row = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_one", Args::new([text("SELECT holder FROM compression_locks WHERE session_id = ? AND expires_at >= ?"), Val::tuple([session_id.clone(), call(world, "time:time", Args::default()).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            item(world, &row, &Val::Int(0)).await?
        })
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_turn_lease`
fn sqlite_coordination_repository_try_acquire_turn_lease(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let holder = locals.shared("holder");
        let ttl_seconds = locals.take("ttl_seconds");
        let patience_s = locals.take("patience_s");
        if !world.is_true(&session_id.get()).await? || !world.is_true(&holder.get()).await? {
            return Ok(Val::Bool(false));
        }
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let expires_at = Shared::of(
            op(
                world,
                Op::Add,
                &now.get(),
                &call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Float(0.1),
                        call(world, "builtins:float", Args::new([ttl_seconds.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await?,
        );
        let store = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_turn_lease.<locals>._do", &[], sqlite_coordination_repository_try_acquire_turn_lease_do, vec![Param { name: "conn", kind: "", default: None }], &[("expires_at", &expires_at), ("holder", &holder), ("now", &now), ("session_id", &session_id), ("store", &store)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &store.get(),
                            "_execute_write",
                            Args::new([do_.clone()]).with("patience_s", patience_s.clone()),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_turn_lease.<locals>._do`
fn sqlite_coordination_repository_try_acquire_turn_lease_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expires_at = locals.shared("expires_at");
        let holder = locals.shared("holder");
        let now = locals.shared("now");
        let session_id = locals.shared("session_id");
        let store = locals.shared("store");
        world.call(&conn, "execute", Args::new([text("DELETE FROM session_turn_leases WHERE expires_at < ?"), Val::tuple([op(world, Op::Sub, &now.get(), &world.look_up("persistence.sqlite.authority.coordination:TURN_LEASE_SWEEP_GRACE_SECONDS").await?).await?])])).await?;
        let conversation_id = call(
            world,
            "persistence.sqlite.authority.coordination:_session_turn_lease_key_on_conn",
            Args::new([store.get(), conn.clone(), session_id.get()]),
        )
        .await?;
        item(world, &call(world, "persistence.sqlite.authority.coordination:_claim_lease_row", Args::new([conn.clone(), text("session_turn_leases"), text("conversation_id"), conversation_id.clone(), holder.get(), now.get(), expires_at.get(), world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_turn_lease.<locals>._do.<locals>.<lambda>", &[], sqlite_coordination_repository_try_acquire_turn_lease_do_lambda, vec![Param { name: "h", kind: "", default: None }, Param { name: "e", kind: "", default: None }], &[("now", &now)])])).await?, &Val::Int(0)).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_turn_lease.<locals>._do.<locals>.<lambda>`
fn sqlite_coordination_repository_try_acquire_turn_lease_do_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let h = locals.take("h");
        let e = locals.take("e");
        let now = locals.shared("now");
        Ok({
            let first_1 = Val::Bool(
                ordered(
                    world,
                    &call(world, "builtins:float", Args::new([e.clone()])).await?,
                    &now.get(),
                    std::cmp::Ordering::is_le,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite.authority.coordination:holder_process_is_dead",
                    Args::new([h.clone()]),
                )
                .await?
            }
        })
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.refresh_turn_lease`
fn sqlite_coordination_repository_refresh_turn_lease(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let holder = locals.shared("holder");
        let ttl_seconds = locals.take("ttl_seconds");
        let patience_s = locals.take("patience_s");
        if !world.is_true(&session_id.get()).await? || !world.is_true(&holder.get()).await? {
            return Ok(Val::Bool(false));
        }
        let expires_at = Shared::of(
            op(
                world,
                Op::Add,
                &call(world, "time:time", Args::default()).await?,
                &call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Float(0.1),
                        call(world, "builtins:float", Args::new([ttl_seconds.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await?,
        );
        let store = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.refresh_turn_lease.<locals>._do", &[], sqlite_coordination_repository_refresh_turn_lease_do, vec![Param { name: "conn", kind: "", default: None }], &[("expires_at", &expires_at), ("holder", &holder), ("session_id", &session_id), ("store", &store)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &store.get(),
                            "_execute_write",
                            Args::new([do_.clone()]).with("patience_s", patience_s.clone()),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.refresh_turn_lease.<locals>._do`
fn sqlite_coordination_repository_refresh_turn_lease_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expires_at = locals.shared("expires_at");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let store = locals.shared("store");
        let conversation_id = call(
            world,
            "persistence.sqlite.authority.coordination:_session_turn_lease_key_on_conn",
            Args::new([store.get(), conn.clone(), session_id.get()]),
        )
        .await?;
        Ok(Val::Bool(ordered(world, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE session_turn_leases SET expires_at = ? WHERE conversation_id = ? AND holder = ?"), Val::tuple([expires_at.get(), conversation_id.clone(), holder.get()])])).await?, "rowcount").await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?))
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_turn_lease`
fn sqlite_coordination_repository_release_turn_lease(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let holder = locals.shared("holder");
        if !world.is_true(&session_id.get()).await? || !world.is_true(&holder.get()).await? {
            return Ok(Val::None);
        }
        let store = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_turn_lease.<locals>._do", &[], sqlite_coordination_repository_release_turn_lease_do, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("session_id", &session_id), ("store", &store)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&store.get(), "_execute_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_turn_lease.<locals>._do`
fn sqlite_coordination_repository_release_turn_lease_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let store = locals.shared("store");
        let conversation_id = call(
            world,
            "persistence.sqlite.authority.coordination:_session_turn_lease_key_on_conn",
            Args::new([store.get(), conn.clone(), session_id.get()]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text(
                        "DELETE FROM session_turn_leases WHERE conversation_id = ? AND holder = ?",
                    ),
                    Val::tuple([conversation_id.clone(), holder.get()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.turn_lease_expires_at`
fn sqlite_coordination_repository_turn_lease_expires_at(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let holder = locals.take("holder");
        if !world.is_true(&session_id).await? || !world.is_true(&holder).await? {
            return Ok(Val::None);
        }
        let store = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&store, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT expires_at FROM session_turn_leases WHERE conversation_id = ? AND holder = ?"), Val::tuple([call(world, "persistence.sqlite.authority.coordination:_session_turn_lease_key_on_conn", Args::new([store.clone(), conn.clone(), session_id.clone()])).await?, holder.clone()])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "builtins:float",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_active_turn_lease_ids`
fn sqlite_coordination_repository_list_active_turn_lease_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = call(world, "time:time", Args::default()).await?;
        let mut done_1 = block(async {
let store = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
let mut rows = Val::None;
let scope_2 = call(world, "persistence.sqlite.authority.coordination:translated", Args::default()).await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
let scope_4 = world.call(&store, "_read_ctx", Args::default()).await?;
let entered_6 = enter(world, &scope_4).await?;
let done_5 = block(async {
let conn = entered_6;
rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT conversation_id, holder FROM session_turn_leases WHERE expires_at > ?"), Val::tuple([now.clone()])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_4, done_5).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_2, done_3).await?;
return Ok(Flow::Return(call(world, "builtins:tuple", Args::new([list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &rows).await?;
while let Some(thing_9) = each_8.next(world).await? {
let [part_10, part_11] = unpack(world, &thing_9).await?;
let conv_id = part_10;
let holder = part_11;
if !(world.is_true(&conv_id).await? && !(world.is_true(&call(world, "persistence.sqlite.authority.coordination:holder_process_is_dead", Args::new([call(world, "builtins:str", Args::new([{ let first_12 = holder.clone();
if world.is_true(&first_12).await? { first_12 } else { text("") } }])).await?])).await?).await?)) { continue; }
all_7.push(call(world, "persistence.sqlite.authority.coordination:SessionId", Args::new([call(world, "builtins:str", Args::new([conv_id.clone()])).await?])).await?);
}
all_7 })])).await?));
}).await;
        if let Err(error_13) = &done_1 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.coordination:logger")
                                .await?,
                            "warning",
                            Args::new([text(
                                "list_active_turn_lease_ids failed; returning empty set",
                            )])
                            .with("exc_info", error_13.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([])));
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

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_unexpired_turn_lease_holders`
fn sqlite_coordination_repository_list_unexpired_turn_lease_holders(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.shared("now");
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_unexpired_turn_lease_holders.<locals>._read", &[], sqlite_coordination_repository_list_unexpired_turn_lease_holders_read, vec![Param { name: "conn", kind: "", default: None }], &[("now", &now)]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(&this, "_ledger_probe_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if rows.is_none() {
            Val::None
        } else {
            call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &rows).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6] = unpack(world, &thing_5).await?;
                        let holder = part_6;
                        all_3.push(holder.clone());
                    }
                    all_3
                })]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_unexpired_turn_lease_holders.<locals>._read`
fn sqlite_coordination_repository_list_unexpired_turn_lease_holders_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.shared("now");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.authority.coordination:table_exists",
                    Args::new([conn.clone(), text("session_turn_leases")]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT holder FROM session_turn_leases WHERE expires_at > ?"),
                            Val::tuple([now.get()]),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.increment_hygiene_failure_streak`
fn sqlite_coordination_repository_increment_hygiene_failure_streak(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.shared("session_key");
        if !world.is_true(&session_key.get()).await? {
            return Ok(Val::Int(1));
        }
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.increment_hygiene_failure_streak.<locals>._do", &[], sqlite_coordination_repository_increment_hygiene_failure_streak_do, vec![Param { name: "conn", kind: "", default: None }], &[("session_key", &session_key)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        "_execute_write",
                        Args::new([do_.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.increment_hygiene_failure_streak.<locals>._do`
fn sqlite_coordination_repository_increment_hygiene_failure_streak_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_key = locals.shared("session_key");
        world.call(&conn, "execute", Args::new([text("INSERT INTO gateway_hygiene_state (session_key, failure_streak)\n                   VALUES (?, 1)\n                   ON CONFLICT(session_key) DO UPDATE SET\n                       failure_streak = gateway_hygiene_state.failure_streak + 1"), Val::tuple([session_key.get()])])).await?;
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT failure_streak FROM gateway_hygiene_state WHERE session_key = ?"), Val::tuple([session_key.get()])])).await?, "fetchone", Args::default()).await?;
        call(
            world,
            "builtins:int",
            Args::new([item(world, &row, &Val::Int(0)).await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reset_hygiene_failure_streak`
fn sqlite_coordination_repository_reset_hygiene_failure_streak(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        if !world.is_true(&session_key).await? {
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_write_sql",
                    Args::new([
                        text("DELETE FROM gateway_hygiene_state WHERE session_key = ?"),
                        Val::tuple([session_key.clone()]),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.request_handoff`
fn sqlite_coordination_repository_request_handoff(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let platform = locals.shared("platform");
        let require_settled = locals.shared("require_settled");
        let holder = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.request_handoff.<locals>._do", &[], sqlite_coordination_repository_request_handoff_do, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("platform", &platform), ("require_settled", &require_settled), ("session_id", &session_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world
                        .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
                        .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            )));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.request_handoff.<locals>._do`
fn sqlite_coordination_repository_request_handoff_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let platform = locals.shared("platform");
        let require_settled = locals.shared("require_settled");
        let session_id = locals.shared("session_id");
        if world.is_true(&require_settled.get()).await? {
            call(
                world,
                "persistence.sqlite.authority.coordination:_require_settled",
                Args::new([holder.get(), conn.clone(), session_id.get()]),
            )
            .await?;
        }
        world.get(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET handoff_state = 'pending', handoff_platform = ?, handoff_error = NULL WHERE id = ? AND (handoff_state IS NULL OR handoff_state IN ('completed', 'failed'))"), Val::tuple([platform.get(), session_id.get()])])).await?, "rowcount").await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.check_handoff_settled`
fn sqlite_coordination_repository_check_handoff_settled(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let holder = Shared::of(
            world
                .call(
                    &world.get(&this, "_store").await?,
                    "holder",
                    Args::default(),
                )
                .await?,
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
world.call(&holder.get(), "_execute_write", Args::new([world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.check_handoff_settled.<locals>.<lambda>", &[], sqlite_coordination_repository_check_handoff_settled_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("session_id", &session_id)])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.check_handoff_settled.<locals>.<lambda>`
fn sqlite_coordination_repository_check_handoff_settled_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        Ok(call(
            world,
            "persistence.sqlite.authority.coordination:_require_settled",
            Args::new([holder.get(), conn.clone(), session_id.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.claim_handoff`
fn sqlite_coordination_repository_claim_handoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(Val::Bool(ordered(world, &world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_write_rowcount", Args::new([text("UPDATE sessions SET handoff_state = 'running' WHERE id = ? AND handoff_state = 'pending'"), Val::tuple([session_id.clone()])])).await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?)));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.complete_handoff`
fn sqlite_coordination_repository_complete_handoff(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_write_sql", Args::new([text("UPDATE sessions SET handoff_state = 'completed', handoff_error = NULL WHERE id = ?"), Val::tuple([session_id.clone()])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.fail_handoff`
fn sqlite_coordination_repository_fail_handoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let error = locals.take("error");
        let only_states = locals.take("only_states");
        let states = if world.is_true(&only_states).await? {
            call(world, "builtins:tuple", Args::new([only_states.clone()])).await?
        } else {
            Val::tuple([])
        };
        let sql = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite.authority.coordination:_HANDOFF_FAIL_SQL")
                    .await?,
                &text("id = ?"),
            )
            .await?,
            &if world.is_true(&states).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str(" AND handoff_state IN (");
                    shown_1 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([list({
                                    let mut all_2 = Vec::new();
                                    let mut each_3 = Each::of(world, &states).await?;
                                    while let Some(thing_4) = each_3.next(world).await? {
                                        let _unused = thing_4;
                                        all_2.push(text("?"));
                                    }
                                    all_2
                                })]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }
            } else {
                text("")
            },
        )
        .await?;
        let scope_5 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            "_write_rowcount",
                            Args::new([
                                sql.clone(),
                                Val::tuple({
                                    let mut all_7 = Vec::new();
                                    all_7.push(
                                        item(
                                            world,
                                            &error,
                                            &slice(world, Val::None, Val::Int(500), Val::None)
                                                .await?,
                                        )
                                        .await?,
                                    );
                                    all_7.push(session_id.clone());
                                    all_7.extend(world.items(&states).await?);
                                    all_7
                                }),
                            ]),
                        )
                        .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            )));
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reclaim_stale_running_handoffs`
fn sqlite_coordination_repository_reclaim_stale_running_handoffs(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let error = locals.shared("error");
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reclaim_stale_running_handoffs.<locals>._do", &[], sqlite_coordination_repository_reclaim_stale_running_handoffs_do, vec![Param { name: "conn", kind: "", default: None }], &[("error", &error)]);
        let mut ids = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.authority.coordination:translated",
                Args::default(),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                ids = {
                    let first_4 = world
                        .call(
                            &world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            "_execute_write",
                            Args::new([do_.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        list(vec![])
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("persistence.sqlite.authority.coordination:logger").await?, "warning", Args::new([text("reclaim_stale_running_handoffs failed; stranded 'running' handoff rows (if any) were left in place")]).with("exc_info", error_5.clone())).await?;
return Ok(Flow::Return(Val::tuple([])));
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &ids).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let sid = thing_8;
                    all_6.push(
                        call(
                            world,
                            "persistence.sqlite.authority.coordination:SessionId",
                            Args::new([sid.clone()]),
                        )
                        .await?,
                    );
                }
                all_6
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reclaim_stale_running_handoffs.<locals>._do`
fn sqlite_coordination_repository_reclaim_stale_running_handoffs_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let error = locals.shared("error");
        let cur = world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "SELECT id FROM sessions WHERE handoff_state = 'running'",
                )]),
            )
            .await?;
        let ids = list({
            let mut all_1 = Vec::new();
            let mut each_2 =
                Each::of(world, &world.call(&cur, "fetchall", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(item(world, &r, &Val::Int(0)).await?);
            }
            all_1
        });
        if world.is_true(&ids).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        op(
                            world,
                            Op::Add,
                            &world
                                .look_up(
                                    "persistence.sqlite.authority.coordination:_HANDOFF_FAIL_SQL",
                                )
                                .await?,
                            &text("handoff_state = 'running'"),
                        )
                        .await?,
                        Val::tuple([item(
                            world,
                            &error.get(),
                            &slice(world, Val::None, Val::Int(500), Val::None).await?,
                        )
                        .await?]),
                    ]),
                )
                .await?;
        }
        Ok(ids.clone())
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_handoff`
fn sqlite_coordination_repository_get_handoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let mut done_1 = block(async {
let row = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_one", Args::new([text("SELECT handoff_state, handoff_platform, handoff_error FROM sessions WHERE id = ?"), Val::tuple([session_id.clone()])])).await?;
if !world.is_true(&row).await? || (item(world, &row, &text("handoff_state")).await?.is_none()) {
return Ok(Flow::Return(Val::None));
}
return Ok(Flow::Return(call(world, "persistence.sqlite.authority.coordination:HandoffState", Args::default().with("state", call(world, "persistence.sqlite.authority.coordination:HandoffStatus", Args::new([item(world, &row, &text("handoff_state")).await?])).await?).with("platform", item(world, &row, &text("handoff_platform")).await?).with("error", item(world, &row, &text("handoff_error")).await?)).await?));
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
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

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_pending_handoffs`
fn sqlite_coordination_repository_list_pending_handoffs(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
let rows = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_all", Args::new([text("SELECT s.*, COALESCE(sp.prompt, s.system_prompt) AS _system_prompt_resolved FROM sessions s LEFT JOIN system_prompts sp ON sp.hash = s.system_prompt_hash WHERE s.handoff_state = 'pending' ORDER BY s.started_at ASC")])).await?;
return Ok(Flow::Return(call(world, "builtins:tuple", Args::new([list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &rows).await?;
while let Some(thing_4) = each_3.next(world).await? {
let r = thing_4;
all_2.push(call(world, "persistence.sqlite.authority.coordination:PendingHandoff", Args::default().with("session_id", call(world, "persistence.sqlite.authority.coordination:SessionId", Args::new([item(world, &r, &text("id")).await?])).await?).with("platform", item(world, &r, &text("handoff_platform")).await?).with("title", item(world, &r, &text("title")).await?).with("started_at", call(world, "builtins:float", Args::new([item(world, &r, &text("started_at")).await?])).await?)).await?);
}
all_2 })])).await?));
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([])));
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

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.has_pending_handoffs`
fn sqlite_coordination_repository_has_pending_handoffs(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !world
                    .call(
                        &world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        "_read_one",
                        Args::new([text(
                            "SELECT 1 FROM sessions WHERE handoff_state = 'pending' LIMIT 1",
                        )]),
                    )
                    .await?
                    .is_none(),
            )));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_dispatch`
fn sqlite_coordination_repository_record_delegation_dispatch(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.take("delegation_id");
        let origin_session = locals.take("origin_session");
        let origin_ui_session_id = locals.take("origin_ui_session_id");
        let parent_session_id = locals.take("parent_session_id");
        let dispatched_at = locals.take("dispatched_at");
        let owner = locals.take("owner");
        let task = locals.take("task");
        let origin_session_id = locals.take("origin_session_id");
        let siblings = locals.take("siblings");
        let now = call(world, "time:time", Args::default()).await?;
        let rows = Shared::of(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple({
                    let mut all_4 = Vec::new();
                    all_4.push(Val::tuple([delegation_id.clone(), task.clone()]));
                    all_4.extend(world.items(&siblings).await?);
                    all_4
                }),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_3).await?;
                let did = part_5;
                let payload = part_6;
                all_1.push(Val::tuple([
                    did.clone(),
                    origin_session.clone(),
                    origin_ui_session_id.clone(),
                    parent_session_id.clone(),
                    dispatched_at.clone(),
                    now.clone(),
                    world.get(&owner, "pid").await?,
                    world.get(&owner, "started_at").await?,
                    call(world, "json:dumps", Args::new([payload.clone()])).await?,
                    origin_session_id.clone(),
                ]));
            }
            all_1
        }));
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_dispatch.<locals>._do", &[], sqlite_coordination_repository_record_delegation_dispatch_do, vec![Param { name: "conn", kind: "", default: None }], &[("rows", &rows)]);
        let scope_7 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            world
                .call(&this, "_ledger_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_7, done_8).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_dispatch.<locals>._do`
fn sqlite_coordination_repository_record_delegation_dispatch_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let rows = locals.shared("rows");
        call(
            world,
            "persistence.sqlite.authority.coordination:reserve_report_slot",
            Args::new([
                conn.clone(),
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &rows.get()).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let row = thing_3;
                        all_1.push(item(world, &row, &Val::Int(0)).await?);
                    }
                    all_1
                }),
            ]),
        )
        .await?;
        let inserted = world.call(&conn, "executemany", Args::new([text("INSERT INTO async_delegations\n                   (delegation_id, origin_session, origin_ui_session_id,\n                    parent_session_id, state, dispatched_at, updated_at,\n                    delivery_state, delivery_attempts, owner_pid,\n                    owner_started_at, task_json, origin_session_id)\n                   VALUES (?, ?, ?, ?, 'running', ?, ?, 'pending', 0, ?, ?, ?, ?)\n                   ON CONFLICT(delegation_id) DO NOTHING"), rows.get()])).await?;
        if !equal(
            world,
            &world.get(&inserted, "rowcount").await?,
            &call(world, "builtins:len", Args::new([rows.get()])).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority.coordination:AuthorityRefusal",
                    Args::new([text("admission_conflict")]).with("field", text("delegation_id")),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.prune_delegation_ledger`
fn sqlite_coordination_repository_prune_delegation_ledger(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cutoff = Shared::of(
            op(
                world,
                Op::Sub,
                &call(world, "time:time", Args::default()).await?,
                &world
                    .look_up(
                        "persistence.sqlite.authority.coordination:DELEGATION_RETENTION_SECONDS",
                    )
                    .await?,
            )
            .await?,
        );
        let keep = Shared::of(
            world
                .look_up("persistence.sqlite.authority.coordination:KEEP_PROTECTED_ROUTES_SQL")
                .await?,
        );
        let settled = Shared::of(
            op(
                world,
                Op::Add,
                &text("state!='running' AND delivery_state!='pending'"),
                &keep.get(),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.prune_delegation_ledger.<locals>._do", &[], sqlite_coordination_repository_prune_delegation_ledger_do, vec![Param { name: "conn", kind: "", default: None }], &[("cutoff", &cutoff), ("keep", &keep), ("settled", &settled)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&this, "_ledger_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.prune_delegation_ledger.<locals>._do`
fn sqlite_coordination_repository_prune_delegation_ledger_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let cutoff = locals.shared("cutoff");
        let keep = locals.shared("keep");
        let settled = locals.shared("settled");
        world.call(&conn, "execute", Args::new([op(world, Op::Add, &text("DELETE FROM async_delegations WHERE delivery_state='delivered' AND updated_at < ?"), &keep.get()).await?, Val::tuple([cutoff.get()])])).await?;
        let settled_count = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([op(
                                world,
                                Op::Add,
                                &text("SELECT COUNT(*) FROM async_delegations WHERE "),
                                &settled.get(),
                            )
                            .await?]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        if ordered(
            world,
            &settled_count,
            &world
                .look_up(
                    "persistence.sqlite.authority.coordination:DELEGATION_MAX_RETAINED_TERMINAL",
                )
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("DELETE FROM async_delegations WHERE delegation_id IN (\n                         SELECT delegation_id FROM async_delegations WHERE ");
shown_1 += &shown(world, &settled.get(), ' ', "").await?;
shown_1.push_str("\n                         ORDER BY CASE delivery_state WHEN 'delivered' THEN 0 ELSE 1 END,\n                                  updated_at ASC LIMIT ?\n                       )");
Val::from(shown_1) }, Val::tuple([op(world, Op::Sub, &settled_count, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_MAX_RETAINED_TERMINAL").await?).await?])])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_completion`
fn sqlite_coordination_repository_record_delegation_completion(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.shared("delegation_id");
        let state = locals.shared("state");
        let completed_at = locals.shared("completed_at");
        let event = locals.shared("event");
        let result = locals.shared("result");
        let delivery = locals.shared("delivery");
        if !contains(
            world,
            &world
                .look_up("persistence.sqlite.authority.coordination:COMPLETION_DELIVERIES")
                .await?,
            &delivery.get(),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority.coordination:AuthorityRefusal",
                    Args::new([text("invalid_params")]).with("field", text("delivery")),
                )
                .await?,
            )
            .await);
        }
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_completion.<locals>._do", &[], sqlite_coordination_repository_record_delegation_completion_do, vec![Param { name: "conn", kind: "", default: None }], &[("completed_at", &completed_at), ("delegation_id", &delegation_id), ("delivery", &delivery), ("event", &event), ("now", &now), ("result", &result), ("state", &state)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_ledger_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_completion.<locals>._do`
fn sqlite_coordination_repository_record_delegation_completion_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let completed_at = locals.shared("completed_at");
        let delegation_id = locals.shared("delegation_id");
        let delivery = locals.shared("delivery");
        let event = locals.shared("event");
        let now = locals.shared("now");
        let result = locals.shared("result");
        let state = locals.shared("state");
        let payload = call(
            world,
            "persistence.sqlite.authority.coordination:_completion_payload",
            Args::new([
                conn.clone(),
                delegation_id.get(),
                event.get(),
                result.get(),
                delivery.get(),
            ]),
        )
        .await?;
        let cursor = world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET state=?, completed_at=?, updated_at=?,\n                   event_json=?, result_json=?, delivery_state=?\n                   WHERE delegation_id=?"), Val::tuple({ let mut all_1 = Vec::new();
all_1.push(state.get());
all_1.push(completed_at.get());
all_1.push(now.get());
all_1.extend(world.items(&payload).await?);
all_1.push(delegation_id.get());
all_1 })])).await?;
        Ok(
            if world
                .is_true(&world.get(&cursor, "rowcount").await?)
                .await?
            {
                call(
                    world,
                    "persistence.sqlite.authority.coordination:DeliveryState",
                    Args::new([item(world, &payload, &Val::Int(2)).await?]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_unit_child`
fn sqlite_coordination_repository_record_unit_child(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.shared("delegation_id");
        let entry = locals.shared("entry");
        if !(world
            .is_instance(
                &entry.get(),
                &world
                    .look_up("persistence.sqlite.authority.coordination:Mapping")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority.coordination:AuthorityRefusal",
                    Args::new([text("invalid_params")]).with("field", text("entry")),
                )
                .await?,
            )
            .await);
        }
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_unit_child.<locals>._do", &[], sqlite_coordination_repository_record_unit_child_do, vec![Param { name: "conn", kind: "", default: None }], &[("delegation_id", &delegation_id), ("entry", &entry)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_ledger_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_unit_child.<locals>._do`
fn sqlite_coordination_repository_record_unit_child_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let delegation_id = locals.shared("delegation_id");
        let entry = locals.shared("entry");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT result_json, delivery_state FROM async_delegations WHERE delegation_id=? AND state='running'"), Val::tuple([delegation_id.get()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        let partial = {
            let first_1 = call(
                world,
                "json:loads",
                Args::new([{
                    let first_2 = item(world, &row, &Val::Int(0)).await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("{}")
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let results = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &{
                let first_6 = world
                    .call(&partial, "get", Args::new([text("results")]))
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let r = thing_5;
                if !(!equal(
                    world,
                    &world
                        .call(&r, "get", Args::new([text("task_index")]))
                        .await?,
                    &world
                        .call(&entry.get(), "get", Args::new([text("task_index")]))
                        .await?,
                )
                .await?)
                {
                    continue;
                }
                all_3.push(r.clone());
            }
            all_3
        });
        world
            .call(
                &results,
                "append",
                Args::new([call(world, "builtins:dict", Args::new([entry.get()])).await?]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET result_json=?, updated_at=? WHERE delegation_id=? AND state='running'"), Val::tuple([call(world, "json:dumps", Args::new([{ let new_7 = NewDict::default();
new_7.put(text("results"), results.clone());
new_7.put(text("partial"), Val::Bool(true));
new_7.done() }])).await?, call(world, "time:time", Args::default()).await?, delegation_id.get()])])).await?;
        call(
            world,
            "persistence.sqlite.authority.coordination:DeliveryState",
            Args::new([item(world, &row, &Val::Int(1)).await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.recover_abandoned_delegations`
fn sqlite_coordination_repository_recover_abandoned_delegations(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let recoveries = locals.shared("recoveries");
        let subagent_recoveries = locals.shared("subagent_recoveries");
        let limits = locals.shared("limits");
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.recover_abandoned_delegations.<locals>._do", &[], sqlite_coordination_repository_recover_abandoned_delegations_do, vec![Param { name: "conn", kind: "", default: None }], &[("limits", &limits), ("now", &now), ("recoveries", &recoveries), ("subagent_recoveries", &subagent_recoveries)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_ledger_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.recover_abandoned_delegations.<locals>._do`
fn sqlite_coordination_repository_recover_abandoned_delegations_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let limits = locals.shared("limits");
        let now = locals.shared("now");
        let recoveries = locals.shared("recoveries");
        let subagent_recoveries = locals.shared("subagent_recoveries");
        call(
            world,
            "persistence.sqlite.authority.coordination:recover_subagents",
            Args::new([
                conn.clone(),
                subagent_recoveries.get(),
                limits.get(),
                now.get(),
            ]),
        )
        .await?;
        let mut recovered = Val::Int(0);
        let mut each_1 = Each::of(world, &recoveries.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let recovery = thing_2;
            let cursor = world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET state='unknown', completed_at=?,\n                       updated_at=?, event_json=?, result_json=?, delivery_state=?\n                       WHERE delegation_id=? AND state=? AND updated_at=?"), Val::tuple({ let mut all_3 = Vec::new();
all_3.push(world.get(&recovery, "completed_at").await?);
all_3.push(now.get());
all_3.extend(world.items(&call(world, "persistence.sqlite.authority.coordination:_completion_payload", Args::new([conn.clone(), world.get(&recovery, "delegation_id").await?, world.get(&recovery, "event").await?, world.get(&recovery, "result").await?, world.get(&recovery, "delivery").await?, world.get(&recovery, "cancelled_error").await?])).await?).await?);
all_3.push(world.get(&recovery, "delegation_id").await?);
all_3.push(world.get(&recovery, "expected_state").await?);
all_3.push(world.get(&recovery, "expected_updated_at").await?);
all_3 })])).await?;
            recovered = change(
                world,
                Op::Add,
                &recovered,
                &world.get(&cursor, "rowcount").await?,
            )
            .await?;
        }
        Ok(recovered.clone())
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.take_replayable_completions`
fn sqlite_coordination_repository_take_replayable_completions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.take_replayable_completions.<locals>._do", &[], sqlite_coordination_repository_take_replayable_completions_do, vec![Param { name: "conn", kind: "", default: None }], &[("now", &now)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_ledger_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.take_replayable_completions.<locals>._do`
fn sqlite_coordination_repository_take_replayable_completions_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.shared("now");
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT delegation_id, event_json, completed_at, dispatched_at\n                   FROM async_delegations WHERE ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.coordination:_STARTUP_REPLAY_SQL").await?, ' ', "").await?;
shown_1.push_str("\n                   ORDER BY completed_at, delegation_id");
Val::from(shown_1) }, call(world, "persistence.sqlite.authority.coordination:_startup_replay_params", Args::new([now.get()])).await?])).await?, "fetchall", Args::default()).await?;
        call(
            world,
            "persistence.sqlite.authority.coordination:_replay_pending",
            Args::new([conn.clone(), rows.clone(), now.get()]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.sweep_orphaned_completions`
fn sqlite_coordination_repository_sweep_orphaned_completions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.shared("now");
        let exclude_ids = locals.shared("exclude_ids");
        let dead_owners = locals.shared("dead_owners");
        let lost_ids = locals.shared("lost_ids");
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.sweep_orphaned_completions.<locals>._do", &[], sqlite_coordination_repository_sweep_orphaned_completions_do, vec![Param { name: "conn", kind: "", default: None }], &[("dead_owners", &dead_owners), ("exclude_ids", &exclude_ids), ("lost_ids", &lost_ids), ("now", &now)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_ledger_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.sweep_orphaned_completions.<locals>._do`
fn sqlite_coordination_repository_sweep_orphaned_completions_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let dead_owners = locals.shared("dead_owners");
        let exclude_ids = locals.shared("exclude_ids");
        let lost_ids = locals.shared("lost_ids");
        let now = locals.shared("now");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT delegation_id, event_json, completed_at, dispatched_at,\n                          owner_pid, owner_started_at, delivery_attempts\n                   FROM async_delegations\n                   WHERE state!='running' AND delivery_state='pending'\n                     AND event_json IS NOT NULL AND updated_at < ?\n                     AND (delivery_claim IS NULL OR delivery_claimed_at < ?)\n                   ORDER BY completed_at, delegation_id"), Val::tuple([op(world, Op::Sub, &now.get(), &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_ORPHAN_STALE_SECONDS").await?).await?, op(world, Op::Sub, &now.get(), &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_CLAIM_STALE_SECONDS").await?).await?])])).await?, "fetchall", Args::default()).await?;
        let orphans = list(vec![]);
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6, part_7, part_8, part_9] =
                unpack(world, &thing_2).await?;
            let delegation_id = part_3;
            let payload = part_4;
            let completed_at = part_5;
            let dispatched_at = part_6;
            let pid = part_7;
            let started = part_8;
            let attempts = part_9;
            if (!contains(world, &lost_ids.get(), &delegation_id).await?)
                && ((contains(world, &exclude_ids.get(), &delegation_id).await?)
                    || (!contains(
                        world,
                        &dead_owners.get(),
                        &call(
                            world,
                            "persistence.sqlite.authority.coordination:RecordedOwner",
                            Args::default()
                                .with("pid", pid.clone())
                                .with("started_at", started.clone()),
                        )
                        .await?,
                    )
                    .await?))
            {
                continue;
            }
            if ordered(world, &{ let first_10 = attempts.clone();
if world.is_true(&first_10).await? { first_10 } else { Val::Int(0) } }, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_MAX_DELIVERY_ATTEMPTS").await?, std::cmp::Ordering::is_ge).await? {
world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET delivery_state='dropped',\n                                  delivery_claim=NULL, delivery_claimed_at=NULL, updated_at=?\n                           WHERE delegation_id=? AND delivery_state='pending'"), Val::tuple([now.get(), delegation_id.clone()])])).await?;
call(world, "persistence.sqlite.authority.coordination:_exhausted_warning", Args::new([delegation_id.clone()])).await?;
continue;
}
            world
                .call(
                    &orphans,
                    "append",
                    Args::new([Val::tuple([
                        delegation_id.clone(),
                        payload.clone(),
                        completed_at.clone(),
                        dispatched_at.clone(),
                    ])]),
                )
                .await?;
        }
        call(
            world,
            "persistence.sqlite.authority.coordination:_replay_pending",
            Args::new([conn.clone(), orphans.clone(), now.get()]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._update_delivery`
fn sqlite_coordination_repository_update_delivery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sql = locals.shared("sql");
        let params = locals.shared("params");
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._update_delivery.<locals>._do", &[], sqlite_coordination_repository_update_delivery_do, vec![Param { name: "conn", kind: "", default: None }], &[("params", &params), ("sql", &sql)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_ledger_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._update_delivery.<locals>._do`
fn sqlite_coordination_repository_update_delivery_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let params = locals.shared("params");
        let sql = locals.shared("sql");
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .get(
                        &world
                            .call(&conn, "execute", Args::new([sql.get(), params.get()]))
                            .await?,
                        "rowcount",
                    )
                    .await?,
                &Val::Int(1),
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.mark_delegation_delivered`
fn sqlite_coordination_repository_mark_delegation_delivered(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.take("delegation_id");
        let now = call(world, "time:time", Args::default()).await?;
        world.call(&this, "_update_delivery", Args::new([text("UPDATE async_delegations SET delivery_state='delivered', delivered_at=?, updated_at=?\n               WHERE delegation_id=? AND delivery_state!='delivered'"), Val::tuple([now.clone(), now.clone(), delegation_id.clone()])])).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.claim_delivery`
fn sqlite_coordination_repository_claim_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.shared("delegation_id");
        let claim_id = locals.shared("claim_id");
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.claim_delivery.<locals>._do", &[], sqlite_coordination_repository_claim_delivery_do, vec![Param { name: "conn", kind: "", default: None }], &[("claim_id", &claim_id), ("delegation_id", &delegation_id), ("now", &now)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_ledger_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.claim_delivery.<locals>._do`
fn sqlite_coordination_repository_claim_delivery_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let claim_id = locals.shared("claim_id");
        let delegation_id = locals.shared("delegation_id");
        let now = locals.shared("now");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT delivery_attempts FROM async_delegations WHERE delegation_id=?"), Val::tuple([delegation_id.get()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "persistence.sqlite.authority.coordination:_claim_pending_delivery",
            Args::new([
                conn.clone(),
                delegation_id.get(),
                claim_id.get(),
                item(world, &row, &Val::Int(0)).await?,
                now.get(),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_delivery`
fn sqlite_coordination_repository_release_delivery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.shared("delegation_id");
        let claim_id = locals.shared("claim_id");
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_delivery.<locals>._do", &[], sqlite_coordination_repository_release_delivery_do, vec![Param { name: "conn", kind: "", default: None }], &[("claim_id", &claim_id), ("delegation_id", &delegation_id), ("now", &now)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_ledger_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_delivery.<locals>._do`
fn sqlite_coordination_repository_release_delivery_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let claim_id = locals.shared("claim_id");
        let delegation_id = locals.shared("delegation_id");
        let now = locals.shared("now");
        let capped = world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET delivery_state='dropped',\n                          delivery_claim=NULL, delivery_claimed_at=NULL, updated_at=?\n                   WHERE delegation_id=? AND delivery_state='pending'\n                     AND delivery_claim=? AND delivery_attempts>=?"), Val::tuple([now.get(), delegation_id.get(), claim_id.get(), world.look_up("persistence.sqlite.authority.coordination:DELEGATION_MAX_DELIVERY_ATTEMPTS").await?])])).await?;
        if equal(world, &world.get(&capped, "rowcount").await?, &Val::Int(1)).await? {
            call(
                world,
                "persistence.sqlite.authority.coordination:_exhausted_warning",
                Args::new([delegation_id.get()]),
            )
            .await?;
            return Ok(Val::Bool(true));
        }
        let cur = world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET delivery_claim=NULL,\n                          delivery_claimed_at=NULL, updated_at=?\n                   WHERE delegation_id=? AND delivery_state='pending'\n                     AND delivery_claim=?"), Val::tuple([now.get(), delegation_id.get(), claim_id.get()])])).await?;
        Ok(Val::Bool(
            equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await?,
        ))
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.defer_delivery`
fn sqlite_coordination_repository_defer_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.take("delegation_id");
        let claim_id = locals.take("claim_id");
        world.call(&this, "_update_delivery", Args::new([text("UPDATE async_delegations SET delivery_claim=NULL,\n                      delivery_claimed_at=NULL, delivery_attempts=MAX(0, delivery_attempts-1),\n                      updated_at=?\n               WHERE delegation_id=? AND delivery_state='pending' AND delivery_claim=?"), Val::tuple([call(world, "time:time", Args::default()).await?, delegation_id.clone(), claim_id.clone()])])).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.drop_delivery`
fn sqlite_coordination_repository_drop_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.take("delegation_id");
        let claim_id = locals.take("claim_id");
        world.call(&this, "_update_delivery", Args::new([text("UPDATE async_delegations SET delivery_state='dropped',\n                      updated_at=?, delivery_claim=NULL,\n                      delivery_claimed_at=NULL\n               WHERE delegation_id=? AND delivery_state='pending'\n                 AND delivery_claim=?"), Val::tuple([call(world, "time:time", Args::default()).await?, delegation_id.clone(), claim_id.clone()])])).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.complete_delivery`
fn sqlite_coordination_repository_complete_delivery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.take("delegation_id");
        let claim_id = locals.take("claim_id");
        let now = call(world, "time:time", Args::default()).await?;
        world.call(&this, "_update_delivery", Args::new([text("UPDATE async_delegations SET delivery_state='delivered',\n                      delivered_at=?, updated_at=?, delivery_claim=NULL,\n                      delivery_claimed_at=NULL\n               WHERE delegation_id=? AND delivery_state='pending'\n                 AND delivery_claim=?"), Val::tuple([now.clone(), now.clone(), delegation_id.clone(), claim_id.clone()])])).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reopen_admitted_completion`
fn sqlite_coordination_repository_reopen_admitted_completion(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.shared("delegation_id");
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reopen_admitted_completion.<locals>._do", &[], sqlite_coordination_repository_reopen_admitted_completion_do, vec![Param { name: "conn", kind: "", default: None }], &[("delegation_id", &delegation_id), ("now", &now)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_ledger_write", Args::new([do_.clone()]))
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reopen_admitted_completion.<locals>._do`
fn sqlite_coordination_repository_reopen_admitted_completion_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let delegation_id = locals.shared("delegation_id");
        let now = locals.shared("now");
        let exhausted = world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET delivery_state='dropped', updated_at=?\n                   WHERE delegation_id=? AND delivery_state='delivered' AND delivery_attempts>=?"), Val::tuple([now.get(), delegation_id.get(), world.look_up("persistence.sqlite.authority.coordination:DELEGATION_MAX_DELIVERY_ATTEMPTS").await?])])).await?;
        if equal(
            world,
            &world.get(&exhausted, "rowcount").await?,
            &Val::Int(1),
        )
        .await?
        {
            call(
                world,
                "persistence.sqlite.authority.coordination:_exhausted_warning",
                Args::new([delegation_id.get()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let reopened = world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET delivery_state='pending',\n                          delivered_at=NULL, updated_at=?\n                   WHERE delegation_id=? AND delivery_state='delivered' AND event_json IS NOT NULL"), Val::tuple([now.get(), delegation_id.get()])])).await?;
        if !equal(
            world,
            &world.get(&reopened, "rowcount").await?,
            &Val::Int(1),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT delegation_id, event_json, completed_at, dispatched_at\n                   FROM async_delegations WHERE delegation_id=?"), Val::tuple([delegation_id.get()])])).await?, "fetchall", Args::default()).await?;
        let offered = call(
            world,
            "persistence.sqlite.authority.coordination:_replay_pending",
            Args::new([conn.clone(), rows.clone(), now.get()]),
        )
        .await?;
        Ok(if world.is_true(&offered).await? {
            item(world, &offered, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.delete_unscheduled_delegation`
fn sqlite_coordination_repository_delete_unscheduled_delegation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.shared("delegation_id");
        let registration_id = locals.shared("registration_id");
        let do_ = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.delete_unscheduled_delegation.<locals>._do", &[], sqlite_coordination_repository_delete_unscheduled_delegation_do, vec![Param { name: "conn", kind: "", default: None }], &[("delegation_id", &delegation_id), ("registration_id", &registration_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&this, "_ledger_write", Args::new([do_.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.delete_unscheduled_delegation.<locals>._do`
fn sqlite_coordination_repository_delete_unscheduled_delegation_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let delegation_id = locals.shared("delegation_id");
        let registration_id = locals.shared("registration_id");
        world.call(&conn, "execute", Args::new([text("DELETE FROM async_delegations WHERE delegation_id=? AND state='running'\n                            AND owner_execution_id IS NULL AND result_json IS NULL\n                            AND json_extract(task_json, '$.registration_id')=?"), Val::tuple([delegation_id.get(), registration_id.get()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_delegation`
fn sqlite_coordination_repository_get_delegation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.shared("delegation_id");
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_delegation.<locals>._read", &[], sqlite_coordination_repository_get_delegation_read, vec![Param { name: "conn", kind: "", default: None }], &[("delegation_id", &delegation_id)]);
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = world
                .call(&this, "_ledger_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.authority.coordination:DelegationRecord",
                Args::default()
                    .with("delegation_id", delegation_id.get())
                    .with("origin_session", item(world, &row, &Val::Int(0)).await?)
                    .with("state", item(world, &row, &Val::Int(1)).await?)
                    .with("dispatched_at", item(world, &row, &Val::Int(2)).await?)
                    .with("completed_at", item(world, &row, &Val::Int(3)).await?)
                    .with(
                        "result",
                        if world
                            .is_true(&item(world, &row, &Val::Int(4)).await?)
                            .await?
                        {
                            call(
                                world,
                                "json:loads",
                                Args::new([item(world, &row, &Val::Int(4)).await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "delivery_state",
                        call(
                            world,
                            "persistence.sqlite.authority.coordination:DeliveryState",
                            Args::new([item(world, &row, &Val::Int(5)).await?]),
                        )
                        .await?,
                    )
                    .with("delivery_attempts", item(world, &row, &Val::Int(6)).await?)
                    .with("origin_session_id", {
                        let first_3 = item(world, &row, &Val::Int(7)).await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    }),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_delegation.<locals>._read`
fn sqlite_coordination_repository_get_delegation_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let delegation_id = locals.shared("delegation_id");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT origin_session, state, dispatched_at, completed_at,\n                          result_json, delivery_state, delivery_attempts,\n                          origin_session_id\n                   FROM async_delegations WHERE delegation_id=?"), Val::tuple([delegation_id.get()])])).await?, "fetchone", Args::default()).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_finished_delegations`
fn sqlite_coordination_repository_list_finished_delegations(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let origin_ui_session_id = locals.take("origin_ui_session_id");
        let parent_session_id = locals.take("parent_session_id");
        let limit = locals.shared("limit");
        let now = locals.take("now");
        let selectors = Shared::of(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("origin_ui_session_id"), origin_ui_session_id.clone()]),
                    Val::tuple([text("parent_session_id"), parent_session_id.clone()]),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let col = part_4;
                let val = part_5;
                if !world.is_true(&val).await? {
                    continue;
                }
                all_1.push(Val::tuple([col.clone(), val.clone()]));
            }
            all_1
        }));
        if !world.is_true(&selectors.get()).await? {
            return Ok(Val::tuple([]));
        }
        let cutoff = Shared::of(op(world, Op::Sub, &if !now.is_none() { now.clone() } else { call(world, "time:time", Args::default()).await? }, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_FAILURE_WINDOW_SECONDS").await?).await?);
        let owner_sql = Shared::of(
            world
                .call(
                    &text(" OR "),
                    "join",
                    Args::new([list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &selectors.get()).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let [part_9, part_10] = unpack(world, &thing_8).await?;
                            let col = part_9;
                            let _unused = part_10;
                            all_6.push({
                                let mut shown_11 = String::new();
                                shown_11 += &shown(world, &col, ' ', "").await?;
                                shown_11.push_str("=?");
                                Val::from(shown_11)
                            });
                        }
                        all_6
                    })]),
                )
                .await?,
        );
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_finished_delegations.<locals>._read", &[], sqlite_coordination_repository_list_finished_delegations_read, vec![Param { name: "conn", kind: "", default: None }], &[("cutoff", &cutoff), ("limit", &limit), ("owner_sql", &owner_sql), ("selectors", &selectors)]);
        let mut rows = Val::None;
        let scope_12 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_12).await?;
        let done_13 = block(async {
            rows = world
                .call(&this, "_ledger_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_12, done_13).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_14 = Vec::new();
                let mut each_15 = Each::of(world, &rows).await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let [part_17, part_18, part_19, part_20, part_21, part_22] =
                        unpack(world, &thing_16).await?;
                    let delegation_id = part_17;
                    let state = part_18;
                    let dispatched_at = part_19;
                    let completed_at = part_20;
                    let task_json = part_21;
                    let result_json = part_22;
                    all_14.push(
                        call(
                            world,
                            "persistence.sqlite.authority.coordination:FinishedDelegationRow",
                            Args::default()
                                .with(
                                    "delegation_id",
                                    call(
                                        world,
                                        "persistence.sqlite.authority.coordination:DelegationId",
                                        Args::new([delegation_id.clone()]),
                                    )
                                    .await?,
                                )
                                .with("state", state.clone())
                                .with("dispatched_at", dispatched_at.clone())
                                .with("completed_at", completed_at.clone())
                                .with(
                                    "task",
                                    call(
                                        world,
                                        "persistence.sqlite.authority.coordination:_json_object",
                                        Args::new([task_json.clone()]),
                                    )
                                    .await?,
                                )
                                .with(
                                    "result",
                                    call(
                                        world,
                                        "persistence.sqlite.authority.coordination:_json_object",
                                        Args::new([result_json.clone()]),
                                    )
                                    .await?,
                                ),
                        )
                        .await?,
                    );
                }
                all_14
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_finished_delegations.<locals>._read`
fn sqlite_coordination_repository_list_finished_delegations_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let cutoff = locals.shared("cutoff");
        let limit = locals.shared("limit");
        let owner_sql = locals.shared("owner_sql");
        let selectors = locals.shared("selectors");
        world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT delegation_id, state, dispatched_at, completed_at, task_json, result_json FROM async_delegations\n                    WHERE (");
shown_1 += &shown(world, &owner_sql.get(), ' ', "").await?;
shown_1.push_str(") AND state!='running' AND completed_at >= ?\n                    ORDER BY completed_at DESC LIMIT ?");
Val::from(shown_1) }, Val::tuple({ let mut all_2 = Vec::new();
all_2.extend(world.items(&world.iterator(&list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &selectors.get()).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_6, part_7] = unpack(world, &thing_5).await?;
let _unused = part_6;
let val = part_7;
all_3.push(val.clone());
}
all_3 })).await?).await?);
all_2.push(cutoff.get());
all_2.push(limit.get());
all_2 })])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_inflight_delegations`
fn sqlite_coordination_repository_list_inflight_delegations(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_inflight_delegations.<locals>._read", &[], sqlite_coordination_repository_list_inflight_delegations_read, vec![Param { name: "conn", kind: "", default: None }], &[]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(&this, "_ledger_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [
                        part_6,
                        part_7,
                        part_8,
                        part_9,
                        part_10,
                        part_11,
                        part_12,
                        part_13,
                        part_14,
                        part_15,
                        part_16,
                        part_17,
                    ] = unpack(world, &thing_5).await?;
                    let delegation_id = part_6;
                    let session_key = part_7;
                    let origin_ui = part_8;
                    let parent_id = part_9;
                    let dispatched_at = part_10;
                    let pid = part_11;
                    let started = part_12;
                    let task_json = part_13;
                    let origin_sid = part_14;
                    let result_json = part_15;
                    let last_state = part_16;
                    let updated_at = part_17;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.authority.coordination:InflightDelegation",
                            Args::default()
                                .with(
                                    "delegation_id",
                                    call(
                                        world,
                                        "persistence.sqlite.authority.coordination:DelegationId",
                                        Args::new([delegation_id.clone()]),
                                    )
                                    .await?,
                                )
                                .with("origin_session", session_key.clone())
                                .with("origin_ui_session_id", origin_ui.clone())
                                .with("parent_session_id", parent_id.clone())
                                .with("dispatched_at", dispatched_at.clone())
                                .with("owner_pid", pid.clone())
                                .with("owner_started_at", started.clone())
                                .with(
                                    "task",
                                    call(
                                        world,
                                        "json:loads",
                                        Args::new([{
                                            let first_18 = task_json.clone();
                                            if world.is_true(&first_18).await? {
                                                first_18
                                            } else {
                                                text("{}")
                                            }
                                        }]),
                                    )
                                    .await?,
                                )
                                .with("origin_session_id", {
                                    let first_19 = origin_sid.clone();
                                    if world.is_true(&first_19).await? {
                                        first_19
                                    } else {
                                        text("")
                                    }
                                })
                                .with(
                                    "result",
                                    if world.is_true(&result_json).await? {
                                        call(world, "json:loads", Args::new([result_json.clone()]))
                                            .await?
                                    } else {
                                        Val::None
                                    },
                                )
                                .with("state", last_state.clone())
                                .with("updated_at", updated_at.clone()),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_inflight_delegations.<locals>._read`
fn sqlite_coordination_repository_list_inflight_delegations_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT delegation_id, origin_session, origin_ui_session_id,\n                          parent_session_id, dispatched_at, owner_pid,\n                          owner_started_at, task_json, origin_session_id, result_json, state, updated_at\n                   FROM async_delegations WHERE state='running'")])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_active_delegation_owners`
fn sqlite_coordination_repository_list_active_delegation_owners(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_active_delegation_owners.<locals>._read", &[], sqlite_coordination_repository_list_active_delegation_owners_read, vec![Param { name: "conn", kind: "", default: None }], &[]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(&this, "_ledger_probe_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if rows.is_none() {
            Val::None
        } else {
            call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &rows).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6, part_7] = unpack(world, &thing_5).await?;
                        let pid = part_6;
                        let started = part_7;
                        all_3.push(
                            call(
                                world,
                                "persistence.sqlite.authority.coordination:RecordedOwner",
                                Args::default()
                                    .with("pid", pid.clone())
                                    .with("started_at", started.clone()),
                            )
                            .await?,
                        );
                    }
                    all_3
                })]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_active_delegation_owners.<locals>._read`
fn sqlite_coordination_repository_list_active_delegation_owners_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.authority.coordination:table_exists",
                    Args::new([conn.clone(), text("async_delegations")]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT owner_pid, owner_started_at FROM async_delegations\n                   WHERE state IN ('running', 'stalling', 'finalizing')")])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.has_replayable_completions`
fn sqlite_coordination_repository_has_replayable_completions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.has_replayable_completions.<locals>._read", &[], sqlite_coordination_repository_has_replayable_completions_read, vec![Param { name: "conn", kind: "", default: None }], &[]);
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !world
                    .call(&this, "_ledger_read", Args::new([read.clone()]))
                    .await?
                    .is_none(),
            )));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.has_replayable_completions.<locals>._read`
fn sqlite_coordination_repository_has_replayable_completions_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT 1 FROM async_delegations WHERE ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.coordination:_STARTUP_REPLAY_SQL").await?, ' ', "").await?;
shown_1.push_str(" LIMIT 1");
Val::from(shown_1) }, call(world, "persistence.sqlite.authority.coordination:_startup_replay_params", Args::new([call(world, "time:time", Args::default()).await?])).await?])).await?, "fetchone", Args::default()).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_owners`
fn sqlite_coordination_repository_list_orphan_completion_owners(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.shared("now");
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_owners.<locals>._read", &[], sqlite_coordination_repository_list_orphan_completion_owners_read, vec![Param { name: "conn", kind: "", default: None }], &[("now", &now)]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(&this, "_ledger_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let pid = part_6;
                    let started = part_7;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.authority.coordination:RecordedOwner",
                            Args::default()
                                .with("pid", pid.clone())
                                .with("started_at", started.clone()),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_owners.<locals>._read`
fn sqlite_coordination_repository_list_orphan_completion_owners_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.shared("now");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT DISTINCT owner_pid, owner_started_at\n                   FROM async_delegations\n                   WHERE state!='running' AND delivery_state='pending'\n                     AND event_json IS NOT NULL AND updated_at < ?\n                     AND (delivery_claim IS NULL OR delivery_claimed_at < ?)"), Val::tuple([op(world, Op::Sub, &now.get(), &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_ORPHAN_STALE_SECONDS").await?).await?, op(world, Op::Sub, &now.get(), &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_CLAIM_STALE_SECONDS").await?).await?])])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completions`
fn sqlite_coordination_repository_list_orphan_completions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.shared("now");
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completions.<locals>._read", &[], sqlite_coordination_repository_list_orphan_completions_read, vec![Param { name: "conn", kind: "", default: None }], &[("now", &now)]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(&this, "_ledger_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7, part_8, part_9] = unpack(world, &thing_5).await?;
                    let delegation_id = part_6;
                    let pid = part_7;
                    let started = part_8;
                    let updated_at = part_9;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.authority.coordination:OrphanCompletion",
                            Args::default()
                                .with(
                                    "delegation_id",
                                    call(
                                        world,
                                        "persistence.sqlite.authority.coordination:DelegationId",
                                        Args::new([delegation_id.clone()]),
                                    )
                                    .await?,
                                )
                                .with(
                                    "owner",
                                    call(
                                        world,
                                        "persistence.sqlite.authority.coordination:RecordedOwner",
                                        Args::default()
                                            .with("pid", pid.clone())
                                            .with("started_at", started.clone()),
                                    )
                                    .await?,
                                )
                                .with("updated_at", updated_at.clone()),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completions.<locals>._read`
fn sqlite_coordination_repository_list_orphan_completions_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.shared("now");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT delegation_id, owner_pid, owner_started_at, updated_at\n                   FROM async_delegations\n                   WHERE state!='running' AND delivery_state='pending'\n                     AND event_json IS NOT NULL AND updated_at < ?\n                     AND (delivery_claim IS NULL OR delivery_claimed_at < ?)\n                   ORDER BY completed_at, delegation_id"), Val::tuple([op(world, Op::Sub, &now.get(), &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_ORPHAN_STALE_SECONDS").await?).await?, op(world, Op::Sub, &now.get(), &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_CLAIM_STALE_SECONDS").await?).await?])])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_offers`
fn sqlite_coordination_repository_list_orphan_completion_offers(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.shared("now");
        let exclude_ids = locals.take("exclude_ids");
        let dead_owners = locals.take("dead_owners");
        let lost_ids = locals.take("lost_ids");
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_offers.<locals>._read", &[], sqlite_coordination_repository_list_orphan_completion_offers_read, vec![Param { name: "conn", kind: "", default: None }], &[("now", &now)]);
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(&this, "_ledger_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(world, "builtins:tuple", Args::new([list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &rows).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_6, part_7, part_8, part_9, part_10, part_11, part_12] = unpack(world, &thing_5).await?;
let delegation_id = part_6;
let payload = part_7;
let completed_at = part_8;
let dispatched_at = part_9;
let pid = part_10;
let started = part_11;
let attempts = part_12;
if !(((contains(world, &lost_ids, &delegation_id).await?) || ((!contains(world, &exclude_ids, &delegation_id).await?) && (contains(world, &dead_owners, &call(world, "persistence.sqlite.authority.coordination:RecordedOwner", Args::default().with("pid", pid.clone()).with("started_at", started.clone())).await?).await?))) && (ordered(world, &{ let first_13 = attempts.clone();
if world.is_true(&first_13).await? { first_13 } else { Val::Int(0) } }, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_MAX_DELIVERY_ATTEMPTS").await?, std::cmp::Ordering::is_lt).await?) && !(world.is_true(&call(world, "persistence.sqlite.authority.coordination:_past_replay_age", Args::new([now.get(), completed_at.clone(), dispatched_at.clone()])).await?).await?)) { continue; }
all_3.push(call(world, "persistence.sqlite.authority.coordination:PendingCompletion", Args::default().with("delegation_id", call(world, "persistence.sqlite.authority.coordination:DelegationId", Args::new([delegation_id.clone()])).await?).with("event", call(world, "json:loads", Args::new([payload.clone()])).await?).with("completed_at", completed_at.clone()).with("dispatched_at", dispatched_at.clone())).await?);
}
all_3 })])).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_offers.<locals>._read`
fn sqlite_coordination_repository_list_orphan_completion_offers_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.shared("now");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT delegation_id, event_json, completed_at, dispatched_at,\n                          owner_pid, owner_started_at, delivery_attempts\n                   FROM async_delegations\n                   WHERE state!='running' AND delivery_state='pending'\n                     AND event_json IS NOT NULL AND updated_at < ?\n                     AND (delivery_claim IS NULL OR delivery_claimed_at < ?)\n                   ORDER BY completed_at, delegation_id"), Val::tuple([op(world, Op::Sub, &now.get(), &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_ORPHAN_STALE_SECONDS").await?).await?, op(world, Op::Sub, &now.get(), &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_CLAIM_STALE_SECONDS").await?).await?])])).await?, "fetchall", Args::default()).await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_admitted_completion`
fn sqlite_coordination_repository_get_admitted_completion(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.shared("delegation_id");
        let read = world.closure("persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_admitted_completion.<locals>._read", &[], sqlite_coordination_repository_get_admitted_completion_read, vec![Param { name: "conn", kind: "", default: None }], &[("delegation_id", &delegation_id)]);
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.authority.coordination:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            row = world
                .call(&this, "_ledger_read", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if row.is_none() || (ordered(world, &item(world, &row, &Val::Int(3)).await?, &world.look_up("persistence.sqlite.authority.coordination:DELEGATION_MAX_DELIVERY_ATTEMPTS").await?, std::cmp::Ordering::is_ge).await?) || world.is_true(&call(world, "persistence.sqlite.authority.coordination:_past_replay_age", Args::new([call(world, "time:time", Args::default()).await?, item(world, &row, &Val::Int(1)).await?, item(world, &row, &Val::Int(2)).await?])).await?).await? {
return Ok(Val::None);
}
        call(
            world,
            "persistence.sqlite.authority.coordination:PendingCompletion",
            Args::default()
                .with("delegation_id", delegation_id.get())
                .with(
                    "event",
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                )
                .with("completed_at", item(world, &row, &Val::Int(1)).await?)
                .with("dispatched_at", item(world, &row, &Val::Int(2)).await?),
        )
        .await
    })
}

/// `persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_admitted_completion.<locals>._read`
fn sqlite_coordination_repository_get_admitted_completion_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let delegation_id = locals.shared("delegation_id");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT event_json, completed_at, dispatched_at, delivery_attempts\n                   FROM async_delegations\n                   WHERE delegation_id=? AND delivery_state='delivered' AND event_json IS NOT NULL"), Val::tuple([delegation_id.get()])])).await?, "fetchone", Args::default()).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority.coordination:_require_settled",
        require_settled
    ),
    code!(
        "persistence.sqlite.authority.coordination:_claim_lease_row",
        claim_lease_row
    ),
    code!(
        "persistence.sqlite.authority.coordination:reserve_report_slot",
        reserve_report_slot
    ),
    code!(
        "persistence.sqlite.authority.coordination:_completion_payload",
        completion_payload
    ),
    code!(
        "persistence.sqlite.authority.coordination:_startup_replay_params",
        startup_replay_params
    ),
    code!(
        "persistence.sqlite.authority.coordination:_replay_pending",
        replay_pending
    ),
    code!(
        "persistence.sqlite.authority.coordination:_past_replay_age",
        past_replay_age
    ),
    code!(
        "persistence.sqlite.authority.coordination:_json_object",
        json_object
    ),
    code!(
        "persistence.sqlite.authority.coordination:_exhausted_warning",
        exhausted_warning
    ),
    code!(
        "persistence.sqlite.authority.coordination:_claim_pending_delivery",
        claim_pending_delivery
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.__init__",
        sqlite_coordination_repository_init
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._ledger_write",
        sqlite_coordination_repository_ledger_write
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._ledger_read",
        sqlite_coordination_repository_ledger_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._ledger_probe_read",
        sqlite_coordination_repository_ledger_probe_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._ledger_setup",
        sqlite_coordination_repository_ledger_setup
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._write_sql_logged",
        sqlite_coordination_repository_write_sql_logged
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_compression_lock",
        sqlite_coordination_repository_try_acquire_compression_lock
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_compression_lock.<locals>._do",
        sqlite_coordination_repository_try_acquire_compression_lock_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_compression_lock.<locals>._do.<locals>.<lambda>",
        sqlite_coordination_repository_try_acquire_compression_lock_do_lambda
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.refresh_compression_lock",
        sqlite_coordination_repository_refresh_compression_lock
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_compression_lock",
        sqlite_coordination_repository_release_compression_lock
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_compression_lock_holder",
        sqlite_coordination_repository_get_compression_lock_holder
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_turn_lease",
        sqlite_coordination_repository_try_acquire_turn_lease
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_turn_lease.<locals>._do",
        sqlite_coordination_repository_try_acquire_turn_lease_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.try_acquire_turn_lease.<locals>._do.<locals>.<lambda>",
        sqlite_coordination_repository_try_acquire_turn_lease_do_lambda
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.refresh_turn_lease",
        sqlite_coordination_repository_refresh_turn_lease
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.refresh_turn_lease.<locals>._do",
        sqlite_coordination_repository_refresh_turn_lease_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_turn_lease",
        sqlite_coordination_repository_release_turn_lease
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_turn_lease.<locals>._do",
        sqlite_coordination_repository_release_turn_lease_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.turn_lease_expires_at",
        sqlite_coordination_repository_turn_lease_expires_at
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_active_turn_lease_ids",
        sqlite_coordination_repository_list_active_turn_lease_ids
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_unexpired_turn_lease_holders",
        sqlite_coordination_repository_list_unexpired_turn_lease_holders
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_unexpired_turn_lease_holders.<locals>._read",
        sqlite_coordination_repository_list_unexpired_turn_lease_holders_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.increment_hygiene_failure_streak",
        sqlite_coordination_repository_increment_hygiene_failure_streak
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.increment_hygiene_failure_streak.<locals>._do",
        sqlite_coordination_repository_increment_hygiene_failure_streak_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reset_hygiene_failure_streak",
        sqlite_coordination_repository_reset_hygiene_failure_streak
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.request_handoff",
        sqlite_coordination_repository_request_handoff
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.request_handoff.<locals>._do",
        sqlite_coordination_repository_request_handoff_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.check_handoff_settled",
        sqlite_coordination_repository_check_handoff_settled
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.check_handoff_settled.<locals>.<lambda>",
        sqlite_coordination_repository_check_handoff_settled_lambda
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.claim_handoff",
        sqlite_coordination_repository_claim_handoff
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.complete_handoff",
        sqlite_coordination_repository_complete_handoff
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.fail_handoff",
        sqlite_coordination_repository_fail_handoff
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reclaim_stale_running_handoffs",
        sqlite_coordination_repository_reclaim_stale_running_handoffs
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reclaim_stale_running_handoffs.<locals>._do",
        sqlite_coordination_repository_reclaim_stale_running_handoffs_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_handoff",
        sqlite_coordination_repository_get_handoff
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_pending_handoffs",
        sqlite_coordination_repository_list_pending_handoffs
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.has_pending_handoffs",
        sqlite_coordination_repository_has_pending_handoffs
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_dispatch",
        sqlite_coordination_repository_record_delegation_dispatch
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_dispatch.<locals>._do",
        sqlite_coordination_repository_record_delegation_dispatch_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.prune_delegation_ledger",
        sqlite_coordination_repository_prune_delegation_ledger
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.prune_delegation_ledger.<locals>._do",
        sqlite_coordination_repository_prune_delegation_ledger_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_completion",
        sqlite_coordination_repository_record_delegation_completion
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_delegation_completion.<locals>._do",
        sqlite_coordination_repository_record_delegation_completion_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_unit_child",
        sqlite_coordination_repository_record_unit_child
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.record_unit_child.<locals>._do",
        sqlite_coordination_repository_record_unit_child_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.recover_abandoned_delegations",
        sqlite_coordination_repository_recover_abandoned_delegations
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.recover_abandoned_delegations.<locals>._do",
        sqlite_coordination_repository_recover_abandoned_delegations_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.take_replayable_completions",
        sqlite_coordination_repository_take_replayable_completions
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.take_replayable_completions.<locals>._do",
        sqlite_coordination_repository_take_replayable_completions_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.sweep_orphaned_completions",
        sqlite_coordination_repository_sweep_orphaned_completions
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.sweep_orphaned_completions.<locals>._do",
        sqlite_coordination_repository_sweep_orphaned_completions_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._update_delivery",
        sqlite_coordination_repository_update_delivery
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository._update_delivery.<locals>._do",
        sqlite_coordination_repository_update_delivery_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.mark_delegation_delivered",
        sqlite_coordination_repository_mark_delegation_delivered
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.claim_delivery",
        sqlite_coordination_repository_claim_delivery
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.claim_delivery.<locals>._do",
        sqlite_coordination_repository_claim_delivery_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_delivery",
        sqlite_coordination_repository_release_delivery
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.release_delivery.<locals>._do",
        sqlite_coordination_repository_release_delivery_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.defer_delivery",
        sqlite_coordination_repository_defer_delivery
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.drop_delivery",
        sqlite_coordination_repository_drop_delivery
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.complete_delivery",
        sqlite_coordination_repository_complete_delivery
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reopen_admitted_completion",
        sqlite_coordination_repository_reopen_admitted_completion
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.reopen_admitted_completion.<locals>._do",
        sqlite_coordination_repository_reopen_admitted_completion_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.delete_unscheduled_delegation",
        sqlite_coordination_repository_delete_unscheduled_delegation
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.delete_unscheduled_delegation.<locals>._do",
        sqlite_coordination_repository_delete_unscheduled_delegation_do
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_delegation",
        sqlite_coordination_repository_get_delegation
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_delegation.<locals>._read",
        sqlite_coordination_repository_get_delegation_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_finished_delegations",
        sqlite_coordination_repository_list_finished_delegations
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_finished_delegations.<locals>._read",
        sqlite_coordination_repository_list_finished_delegations_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_inflight_delegations",
        sqlite_coordination_repository_list_inflight_delegations
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_inflight_delegations.<locals>._read",
        sqlite_coordination_repository_list_inflight_delegations_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_active_delegation_owners",
        sqlite_coordination_repository_list_active_delegation_owners
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_active_delegation_owners.<locals>._read",
        sqlite_coordination_repository_list_active_delegation_owners_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.has_replayable_completions",
        sqlite_coordination_repository_has_replayable_completions
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.has_replayable_completions.<locals>._read",
        sqlite_coordination_repository_has_replayable_completions_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_owners",
        sqlite_coordination_repository_list_orphan_completion_owners
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_owners.<locals>._read",
        sqlite_coordination_repository_list_orphan_completion_owners_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completions",
        sqlite_coordination_repository_list_orphan_completions
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completions.<locals>._read",
        sqlite_coordination_repository_list_orphan_completions_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_offers",
        sqlite_coordination_repository_list_orphan_completion_offers
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.list_orphan_completion_offers.<locals>._read",
        sqlite_coordination_repository_list_orphan_completion_offers_read
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_admitted_completion",
        sqlite_coordination_repository_get_admitted_completion
    ),
    code!(
        "persistence.sqlite.authority.coordination:SQLiteCoordinationRepository.get_admitted_completion.<locals>._read",
        sqlite_coordination_repository_get_admitted_completion_read
    ),
];
