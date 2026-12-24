//! `persistence.sqlite.authority._runtime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._runtime:_typed`
fn typed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let mut typed = Val::None;
        if contains(
            world,
            &world
                .look_up("persistence.sqlite.authority._runtime:_FENCE_KINDS")
                .await?,
            &world.get(&exc, "reason").await?,
        )
        .await?
        {
            typed = call(
                world,
                "persistence.sqlite.authority._runtime:FenceStale",
                Args::new([
                    item(
                        world,
                        &world
                            .look_up("persistence.sqlite.authority._runtime:_FENCE_KINDS")
                            .await?,
                        &world.get(&exc, "reason").await?,
                    )
                    .await?,
                    text("authority"),
                    text(""),
                ]),
            )
            .await?;
        } else if equal(
            world,
            &world.get(&exc, "reason").await?,
            &text("unknown_execution"),
        )
        .await?
        {
            typed = call(
                world,
                "persistence.sqlite.authority._runtime:UnknownExecution",
                Args::new([text("authority"), text("")]),
            )
            .await?;
        } else if equal(
            world,
            &world.get(&exc, "reason").await?,
            &text("permission_denied"),
        )
        .await?
        {
            typed = call(
                world,
                "persistence.sqlite.authority._runtime:ProofRejected",
                Args::new([text("authority"), text("")]),
            )
            .await?;
        } else {
            return Ok(exc.clone());
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&exc, "field").await?,
                world.get(&exc, "detail").await?,
            ]),
        )
        .await?;
        world.set(&typed, "field", part_1).await?;
        world.set(&typed, "detail", part_2).await?;
        Ok(typed.clone())
    })
}

/// `persistence.sqlite.authority._runtime:refused`
fn refused(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.authority._runtime:refusals",
                Args::new([holder.clone(), session_id.clone()]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                locals.give(Val::None).await?;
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
                    .look_up("persistence.sqlite.authority._runtime:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    if !is_same(
                        &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                        &world
                            .look_up("persistence.sqlite.authority._runtime:AuthorityRefusal")
                            .await?,
                    ) {
                        return Err(error_4.clone());
                    }
                    let typed = call(
                        world,
                        "persistence.sqlite.authority._runtime:_typed",
                        Args::new([exc.clone()]),
                    )
                    .await?;
                    if is_same(&typed, &exc) {
                        return Err(error_4.clone());
                    }
                    return Err(raised_from(world, &typed, &exc).await);
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime:_text`
fn text_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&value).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &Val::Int(1024),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `persistence.sqlite.authority._runtime:_sqlite_text`
fn sqlite_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        if world
            .is_true(&world.call(&text_, "isascii", Args::default()).await?)
            .await?
        {
            return Ok(text_.clone());
        }
        let mut done_1 = block(async {
            world
                .call(&text_, "encode", Args::new([text("utf-8")]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:UnicodeEncodeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &world
                                    .call(
                                        &text_,
                                        "encode",
                                        Args::new([text("utf-16-le"), text("surrogatepass")]),
                                    )
                                    .await?,
                                "decode",
                                Args::new([text("utf-16-le"), text("replace")]),
                            )
                            .await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(text_.clone())
    })
}

/// `persistence.sqlite.authority._runtime:_sqlite_payload_json`
fn sqlite_payload_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let encoded = call(
            world,
            "persistence.sqlite.authority._runtime:canonical_json",
            Args::new([value.clone()]),
        )
        .await?;
        if world
            .is_true(&world.call(&encoded, "isascii", Args::default()).await?)
            .await?
        {
            return Ok(encoded.clone());
        }
        let mut done_1 = block(async {
            world
                .call(&encoded, "encode", Args::new([text("utf-8")]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:UnicodeEncodeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "json:dumps",
                            Args::new([value.clone()])
                                .with("ensure_ascii", Val::Bool(true))
                                .with("sort_keys", Val::Bool(true))
                                .with("separators", Val::tuple([text(","), text(":")]))
                                .with("allow_nan", Val::Bool(false)),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(encoded.clone())
    })
}

/// `persistence.sqlite.authority._runtime:_epoch`
fn epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("SELECT epoch FROM runtime_epoch WHERE singleton=1")]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if (!is_same(
            &call(world, "builtins:type", Args::new([epoch.clone()])).await?,
            &world.name("builtins:int")?,
        )) || row.is_none()
            || (!equal(world, &item(world, &row, &Val::Int(0)).await?, &epoch).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("stale_epoch")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime:_session`
fn session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id=?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.authority._runtime:_admission`
fn admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let mut row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM session_admissions WHERE admission_id=?"),
                            Val::tuple([admission_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            row = call(
                world,
                "persistence.sqlite.authority._runtime:terminal_admission",
                Args::new([conn.clone(), admission_id.clone()]),
            )
            .await?;
        }
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.authority._runtime:_execution_rows`
fn execution_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        if item(world, &row, &text("generation")).await?.is_none() {
            return Ok(list(vec![row.clone()]));
        }
        Ok({
            let first_1 = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM session_admissions WHERE target_session_id=? AND status IN ('started','unknown') AND owner_epoch IS ? AND generation=? ORDER BY seq"), Val::tuple([item(world, &row, &text("target_session_id")).await?, item(world, &row, &text("owner_epoch")).await?, item(world, &row, &text("generation")).await?])])).await?, "fetchall", Args::default()).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![row.clone()])
            }
        })
    })
}

/// `persistence.sqlite.authority._runtime:_retire_admission_workers`
fn retire_admission_workers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        let owner_epoch = locals.take("owner_epoch");
        let lineage = call(
            world,
            "json:loads",
            Args::new([item(world, &row, &text("lineage_json")).await?]),
        )
        .await?;
        let targets = call(
            world,
            "builtins:list",
            Args::new([set(
                world,
                vec![
                    item(world, &row, &text("target_session_id")).await?,
                    if world.is_true(&lineage).await? {
                        item(world, &lineage, &Val::Int(-1)).await?
                    } else {
                        item(world, &row, &text("target_session_id")).await?
                    },
                ],
            )
            .await?]),
        )
        .await?;
        let scope = {
            let mut shown_1 = String::new();
            shown_1.push_str("session_id IN (");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &text(","),
                        "join",
                        Args::new([op(
                            world,
                            Op::Mul,
                            &text("?"),
                            &call(world, "builtins:len", Args::new([targets.clone()])).await?,
                        )
                        .await?]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(") AND generation=? AND owner_epoch=?");
            Val::from(shown_1)
        };
        let clear_detached_reservation = world
            .look_up("persistence.sqlite.workers._runtime_workers:clear_detached_reservation")
            .await?;
        let compact_terminal_receipts = world
            .look_up("persistence.sqlite.workers._runtime_workers:compact_terminal_receipts")
            .await?;
        world
            .call(
                &clear_detached_reservation,
                "__call__",
                Args::new([
                    conn.clone(),
                    op(
                        world,
                        Op::Add,
                        &text("admission-worker:"),
                        &item(world, &row, &text("admission_id")).await?,
                    )
                    .await?,
                ]),
            )
            .await?;
        let mut each_2 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                {
                                    let mut shown_5 = String::new();
                                    shown_5.push_str(
                                        "SELECT execution_id FROM worker_executions WHERE ",
                                    );
                                    shown_5 += &shown(world, &scope, ' ', "").await?;
                                    shown_5.push_str(" AND status!='terminal'");
                                    Val::from(shown_5)
                                },
                                Val::tuple({
                                    let mut all_6 = Vec::new();
                                    all_6.extend(world.items(&targets).await?);
                                    all_6.push(item(world, &row, &text("generation")).await?);
                                    all_6.push(owner_epoch.clone());
                                    all_6
                                }),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4] = unpack(world, &thing_3).await?;
            let execution_id = part_4;
            world
                .call(
                    &compact_terminal_receipts,
                    "__call__",
                    Args::new([conn.clone(), execution_id.clone()]),
                )
                .await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_7 = String::new();
                        shown_7.push_str("UPDATE worker_executions SET status='terminal' WHERE ");
                        shown_7 += &shown(world, &scope, ' ', "").await?;
                        Val::from(shown_7)
                    },
                    Val::tuple({
                        let mut all_8 = Vec::new();
                        all_8.extend(world.items(&targets).await?);
                        all_8.push(item(world, &row, &text("generation")).await?);
                        all_8.push(owner_epoch.clone());
                        all_8
                    }),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime:_row`
fn row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        if row.is_none() {
            return Ok(Val::None);
        }
        let result = call(world, "builtins:dict", Args::new([row.clone()])).await?;
        put_item(
            world,
            &result,
            &text("payload"),
            call(
                world,
                "json:loads",
                Args::new([world
                    .call(&result, "pop", Args::new([text("payload_json")]))
                    .await?]),
            )
            .await?,
        )
        .await?;
        world
            .call(&result, "pop", Args::new([text("payload_digest")]))
            .await?;
        world
            .call(&result, "pop", Args::new([text("lineage_json")]))
            .await?;
        world
            .call(&result, "pop", Args::new([text("retired_at"), Val::None]))
            .await?;
        Ok(result.clone())
    })
}

/// `persistence.sqlite.authority._runtime:_requeue_transfer`
fn requeue_transfer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let epoch = locals.take("epoch");
        let generation = locals.take("generation");
        Ok(Val::Bool(equal(world, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='queued',outcome=NULL,generation=NULL WHERE admission_id=? AND status='terminal' AND outcome=? AND owner_epoch=? AND generation=?"), Val::tuple([admission_id.clone(), world.look_up("persistence.sqlite.authority._runtime:STEERING").await?, epoch.clone(), generation.clone()])])).await?, "rowcount").await?, &Val::Int(1)).await?))
    })
}

/// `persistence.sqlite.authority._runtime:settle_steer_transfers`
fn settle_steer_transfers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let generation = locals.take("generation");
        let transfers = locals.take("transfers");
        let outcome = locals.take("outcome");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &{
                        let first_5 = transfers.clone();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let admission_id = part_3;
            let delivered = part_4;
            if !world.is_true(&delivered).await? {
                call(
                    world,
                    "persistence.sqlite.authority._runtime:_requeue_transfer",
                    Args::new([conn.clone()])
                        .with("admission_id", admission_id.clone())
                        .with("epoch", epoch.clone())
                        .with("generation", generation.clone()),
                )
                .await?;
                continue;
            }
            world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET outcome=? WHERE admission_id=? AND status='terminal' AND outcome=? AND owner_epoch=? AND generation=?"), Val::tuple([if equal(world, &outcome, &text("completed")).await? { text("steered") } else { text("interrupted") }, admission_id.clone(), world.look_up("persistence.sqlite.authority._runtime:STEERING").await?, epoch.clone(), generation.clone()])])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime:replacement_binding`
fn replacement_binding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.authority._runtime:REPLACEMENT_PREFIX")
                .await?,
            &call(
                world,
                "persistence.sqlite.authority._runtime:admission_fingerprint",
                Args::default()
                    .with("canonical_target", session_id.clone())
                    .with("payload", {
                        let new_1 = NewDict::default();
                        new_1.put(text("principal"), principal_id.clone());
                        new_1.put(text("request"), request_id.clone());
                        new_1.done()
                    }),
            )
            .await?,
        )
        .await
    })
}

/// `persistence.sqlite.authority._runtime:retire_replaced_input`
fn retire_replaced_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let binding = locals.take("binding");
        let row = call(
            world,
            "persistence.sqlite.authority._runtime:_admission",
            Args::new([conn.clone(), admission_id.clone()]),
        )
        .await?;
        if !equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("queued"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("admission_started")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    world
                        .look_up("persistence.sqlite.authority._runtime:_CANCEL_QUEUED")
                        .await?,
                    Val::tuple([admission_id.clone()]),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("INSERT OR REPLACE INTO state_meta(key,value) VALUES(?,?)"),
                    Val::tuple([
                        binding.clone(),
                        call(world, "json:dumps", Args::new([admission_id.clone()])).await?,
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime:check_replaced_input`
fn check_replaced_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let binding = locals.take("binding");
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([binding.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if saved.is_none()
            || (!equal(
                world,
                &call(
                    world,
                    "json:loads",
                    Args::new([item(world, &saved, &Val::Int(0)).await?]),
                )
                .await?,
                &admission_id,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime:replay_mutation_receipt`
fn replay_mutation_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let digest = locals.take("digest");
        let old = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if old.is_none() {
            return Ok(Val::None);
        }
        let receipt = call(
            world,
            "json:loads",
            Args::new([item(world, &old, &Val::Int(0)).await?]),
        )
        .await?;
        if !equal(
            world,
            &item(world, &receipt, &text("digest")).await?,
            &digest,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        item(world, &receipt, &text("result")).await
    })
}

/// `persistence.sqlite.authority._runtime:_worker_public`
fn worker_public(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let result = call(world, "builtins:dict", Args::new([row.clone()])).await?;
        world
            .call(&result, "pop", Args::new([text("adoption_digest")]))
            .await?;
        Ok(result.clone())
    })
}

/// `persistence.sqlite.authority._runtime:_worker_assignment`
fn worker_assignment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM worker_executions WHERE execution_id=?"),
                            Val::tuple([execution_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
            world,
            &item(world, &row, &text("session_id")).await?,
            &session_id,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        if (!is_same(
            &call(world, "builtins:type", Args::new([generation.clone()])).await?,
            &world.name("builtins:int")?,
        )) || (!equal(
            world,
            &item(world, &row, &text("generation")).await?,
            &generation,
        )
        .await?)
            || (!equal(
                world,
                &item(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._runtime:_session",
                        Args::new([conn.clone(), session_id.clone()]),
                    )
                    .await?,
                    &text("runtime_generation"),
                )
                .await?,
                &generation,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.authority._runtime:_linked_worker_execution`
fn linked_worker_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let owner_epoch = locals.take("owner_epoch");
        let statuses = locals.take("statuses");
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &statuses).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SELECT * FROM session_admissions\n        WHERE generation=? AND owner_epoch=? AND status IN (");
shown_4 += &shown(world, &placeholders, ' ', "").await?;
shown_4.push_str(")\n          AND (target_session_id=? OR EXISTS (\n              SELECT 1 FROM json_each(session_admissions.lineage_json) WHERE value=?\n          )) ORDER BY seq");
Val::from(shown_4) }, Val::tuple({ let mut all_5 = Vec::new();
all_5.push(generation.clone());
all_5.push(owner_epoch.clone());
all_5.extend(world.items(&statuses).await?);
all_5.push(session_id.clone());
all_5.push(session_id.clone());
all_5 })])).await?, "fetchall", Args::default()).await?;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([set(world, {
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &rows).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let row = thing_8;
                        all_6.push(item(world, &row, &text("target_session_id")).await?);
                    }
                    all_6
                })
                .await?]),
            )
            .await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._runtime:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        Ok(rows.clone())
    })
}

/// `persistence.sqlite.authority._runtime:_secret_digest`
fn secret_digest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let secret = locals.take("secret");
        call(
            world,
            "persistence.sqlite.authority._runtime:_text",
            Args::new([secret.clone()]),
        )
        .await?;
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(&secret, "encode", Args::new([text("utf-8")]))
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.authority._runtime:terminal_api_admissions`
fn terminal_api_admissions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let request_id = locals.take("request_id");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key GLOB ? AND json_extract(value, '$.principal_id')='api' AND json_extract(value, '$.request_id')=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._runtime:ADMISSION_PREFIX").await?, &text("*")).await?, request_id.clone()])])).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.authority._runtime:terminal_admission`
fn terminal_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([op(
                                world,
                                Op::Add,
                                &world
                                    .look_up(
                                        "persistence.sqlite.authority._runtime:ADMISSION_PREFIX",
                                    )
                                    .await?,
                                &admission_id,
                            )
                            .await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&saved).await? {
            call(
                world,
                "json:loads",
                Args::new([item(world, &saved, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority._runtime:retry_terminal_admission`
fn retry_terminal_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.take("epoch");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let payload = locals.take("payload");
        let intent = locals.take("intent");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([principal_id.clone(), session_id.clone(), request_id.clone()]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            call(
                world,
                "persistence.sqlite.authority._runtime:_text",
                Args::new([value.clone()]),
            )
            .await?;
        }
        let digest = call(
            world,
            "persistence.sqlite.authority._runtime:admission_fingerprint",
            Args::default()
                .with("canonical_target", session_id.clone())
                .with("payload", {
                    let new_3 = NewDict::default();
                    new_3.put(
                        text("input"),
                        call(
                            world,
                            "persistence.sqlite.authority._runtime:retry_input",
                            Args::new([call(
                                world,
                                "json:loads",
                                Args::new([call(
                                    world,
                                    "persistence.sqlite.authority._runtime:_sqlite_payload_json",
                                    Args::new([payload.clone()]),
                                )
                                .await?]),
                            )
                            .await?]),
                        )
                        .await?,
                    );
                    new_3.put(text("intent"), intent.clone());
                    new_3.done()
                }),
        )
        .await?;
        let scope_4 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
let conn = entered_6;
call(world, "persistence.sqlite.authority._runtime:_epoch", Args::new([conn.clone(), epoch.clone()])).await?;
let retired_prefix = world.look_up("persistence.sqlite.conversation._store.retirement:RETIRED_PREFIX").await?;
if !(world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &retired_prefix, &session_id).await?])])).await?, "fetchone", Args::default()).await?).await?) {
return Ok(Flow::Return(Val::None));
}
let saved = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([call(world, "persistence.sqlite.authority._runtime:identity_key", Args::new([principal_id.clone(), session_id.clone(), request_id.clone()])).await?])])).await?, "fetchone", Args::default()).await?;
if saved.is_none() {
return Err(raised(world, &call(world, "persistence.sqlite.authority._runtime:AuthorityRefusal", Args::new([text("not_found")])).await?).await);
}
let row = call(world, "persistence.sqlite.authority._runtime:terminal_admission", Args::new([conn.clone(), call(world, "json:loads", Args::new([item(world, &saved, &Val::Int(0)).await?])).await?])).await?;
if !equal(world, &item(world, &row, &text("payload_digest")).await?, &digest).await? {
return Err(raised(world, &call(world, "persistence.sqlite.authority._runtime:AuthorityRefusal", Args::new([text("admission_conflict")]).all_named(&world.look_up("persistence.sqlite.authority._runtime:ADMITTED_REQUEST_CONFLICT").await?, world).await?).await?).await);
}
return Ok(Flow::Return(call(world, "persistence.sqlite.authority._runtime:_row", Args::new([row.clone()])).await?));
}).await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.authority._runtime:_typed", typed),
    code!("persistence.sqlite.authority._runtime:refused", refused),
    code!("persistence.sqlite.authority._runtime:_text", text_),
    code!(
        "persistence.sqlite.authority._runtime:_sqlite_text",
        sqlite_text
    ),
    code!(
        "persistence.sqlite.authority._runtime:_sqlite_payload_json",
        sqlite_payload_json
    ),
    code!("persistence.sqlite.authority._runtime:_epoch", epoch),
    code!("persistence.sqlite.authority._runtime:_session", session),
    code!(
        "persistence.sqlite.authority._runtime:_admission",
        admission
    ),
    code!(
        "persistence.sqlite.authority._runtime:_execution_rows",
        execution_rows
    ),
    code!(
        "persistence.sqlite.authority._runtime:_retire_admission_workers",
        retire_admission_workers
    ),
    code!("persistence.sqlite.authority._runtime:_row", row),
    code!(
        "persistence.sqlite.authority._runtime:_requeue_transfer",
        requeue_transfer
    ),
    code!(
        "persistence.sqlite.authority._runtime:settle_steer_transfers",
        settle_steer_transfers
    ),
    code!(
        "persistence.sqlite.authority._runtime:replacement_binding",
        replacement_binding
    ),
    code!(
        "persistence.sqlite.authority._runtime:retire_replaced_input",
        retire_replaced_input
    ),
    code!(
        "persistence.sqlite.authority._runtime:check_replaced_input",
        check_replaced_input
    ),
    code!(
        "persistence.sqlite.authority._runtime:replay_mutation_receipt",
        replay_mutation_receipt
    ),
    code!(
        "persistence.sqlite.authority._runtime:_worker_public",
        worker_public
    ),
    code!(
        "persistence.sqlite.authority._runtime:_worker_assignment",
        worker_assignment
    ),
    code!(
        "persistence.sqlite.authority._runtime:_linked_worker_execution",
        linked_worker_execution
    ),
    code!(
        "persistence.sqlite.authority._runtime:_secret_digest",
        secret_digest
    ),
    code!(
        "persistence.sqlite.authority._runtime:terminal_api_admissions",
        terminal_api_admissions
    ),
    code!(
        "persistence.sqlite.authority._runtime:terminal_admission",
        terminal_admission
    ),
    code!(
        "persistence.sqlite.authority._runtime:retry_terminal_admission",
        retry_terminal_admission
    ),
];
