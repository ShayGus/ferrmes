//! `persistence.sqlite.workers._gateway` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.workers._gateway:verify_claim`
fn verify_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let params = locals.take("params");
        let claim = locals.take("claim");
        let target = item(world, &params, &text("session_id")).await?;
        let mut row = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT * FROM worker_executions WHERE execution_id=?"),
                                Val::tuple([item(world, &params, &text("execution_id")).await?]),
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
                        "persistence.sqlite.workers._gateway:AuthorityRefusal",
                        Args::new([text("not_found")]),
                    )
                    .await?,
                )
                .await);
            }
            if !equal(
                world,
                &item(world, &row, &text("session_id")).await?,
                &target,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._gateway:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
            if (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &params, &text("generation")).await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            )) || (!equal(
                world,
                &item(world, &row, &text("generation")).await?,
                &item(world, &params, &text("generation")).await?,
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._gateway:AuthorityRefusal",
                        Args::new([text("stale_generation")]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "hmac:compare_digest",
                        Args::new([
                            item(world, &row, &text("adoption_digest")).await?,
                            call(
                                world,
                                "persistence.sqlite.workers._gateway:_secret_digest",
                                Args::new([claim.clone()]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._gateway:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(row.clone())
    })
}

/// `persistence.sqlite.workers._gateway:reserve_admission_worker`
fn reserve_admission_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let principal_id = locals.shared("principal_id");
        let profile_id = locals.shared("profile_id");
        let pid = locals.shared("pid");
        let birth = locals.shared("birth");
        let secret = locals.shared("secret");
        let rule = locals.shared("rule");
        let worker_subject = locals.shared("worker_subject");
        let detach_socket = locals.shared("detach_socket");
        let write = world.closure(
            "persistence.sqlite.workers._gateway:reserve_admission_worker.<locals>.write",
            &[],
            reserve_admission_worker_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("admission_id", &admission_id),
                ("birth", &birth),
                ("detach_socket", &detach_socket),
                ("epoch", &epoch),
                ("pid", &pid),
                ("principal_id", &principal_id),
                ("profile_id", &profile_id),
                ("rule", &rule),
                ("secret", &secret),
                ("worker_subject", &worker_subject),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.workers._gateway:reserve_admission_worker.<locals>.write`
fn reserve_admission_worker_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.shared("admission_id");
        let birth = locals.shared("birth");
        let detach_socket = locals.shared("detach_socket");
        let epoch = locals.shared("epoch");
        let pid = locals.shared("pid");
        let principal_id = locals.shared("principal_id");
        let profile_id = locals.shared("profile_id");
        let rule = locals.shared("rule");
        let secret = locals.shared("secret");
        let worker_subject = locals.shared("worker_subject");
        call(
            world,
            "persistence.sqlite.workers._gateway:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let admission = call(
            world,
            "persistence.sqlite.workers._gateway:_admission",
            Args::new([conn.clone(), admission_id.get()]),
        )
        .await?;
        if (!equal(
            world,
            &item(world, &admission, &text("status")).await?,
            &text("started"),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &admission, &text("owner_epoch")).await?,
                &epoch.get(),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("producer_not_started")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:same_owner",
                    Args::new([
                        item(world, &admission, &text("principal_id")).await?,
                        principal_id.get(),
                        rule.get(),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &admission, &text("target_session_id")).await?,
                item(world, &admission, &text("generation")).await?,
            ]),
        )
        .await?;
        let owner = part_1;
        let generation = part_2;
        if !equal(
            world,
            &item(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:_session",
                    Args::new([conn.clone(), owner.clone()]),
                )
                .await?,
                &text("runtime_generation"),
            )
            .await?,
            &generation,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        let local_physical_target = world
            .look_up("persistence.sqlite.authority._local:local_physical_target")
            .await?;
        let sid = world
            .call(
                &local_physical_target,
                "__call__",
                Args::new([conn.clone(), owner.clone()]),
            )
            .await?;
        let execution_id = op(
            world,
            Op::Add,
            &text("admission-worker:"),
            &admission_id.get(),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT 1 FROM worker_executions WHERE execution_id=?"),
                                    Val::tuple([execution_id.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM worker_executions WHERE session_id=? AND status!='terminal'"), Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?).await? {
return Err(raised(world, &call(world, "persistence.sqlite.workers._gateway:AuthorityRefusal", Args::new([text("stale_generation")])).await?).await);
}
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_generation=? WHERE id=?"),
                    Val::tuple([generation.clone(), sid.clone()]),
                ]),
            )
            .await?;
        if !equal(world, &sid, &owner).await? {
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:_execution_rows",
                    Args::new([conn.clone(), admission.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let member = thing_4;
                world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET lineage_json=json_insert(lineage_json,'$[#]',?) WHERE admission_id=?"), Val::tuple([sid.clone(), item(world, &member, &text("admission_id")).await?])])).await?;
            }
        }
        let scope = call(
            world,
            "builtins:dict",
            Args::default()
                .with("profile_id", profile_id.get())
                .with("session_id", sid.clone())
                .with("execution_id", execution_id.clone())
                .with("generation", generation.clone())
                .with("pid", pid.get())
                .with("birth", birth.get())
                .with("secret", secret.get()),
        )
        .await?;
        let claim = call(
            world,
            "persistence.sqlite.workers._gateway:admission_fingerprint",
            Args::default().with("canonical_target", sid.clone()).with(
                "payload",
                op(world, Op::Or, &scope, &{
                    let new_5 = NewDict::default();
                    new_5.put(text("principal"), {
                        let first_6 = worker_subject.get();
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            principal_id.get()
                        }
                    });
                    new_5.done()
                })
                .await?,
            ),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO worker_executions(execution_id,session_id,kind,owner_epoch,generation,status,adoption_digest) VALUES(?,?,'compute',?,?,'registered',?)"), Val::tuple([execution_id.clone(), sid.clone(), epoch.get(), generation.clone(), call(world, "persistence.sqlite.workers._gateway:_secret_digest", Args::new([claim.clone()])).await?])])).await?;
        if !detach_socket.get().is_none() {
            call(
                world,
                "persistence.sqlite.workers._gateway:declare_detached_worker",
                Args::new([
                    conn.clone(),
                    scope.clone(),
                    admission_id.get(),
                    detach_socket.get(),
                ]),
            )
            .await?;
        }
        op(world, Op::Or, &scope, &{
            let new_7 = NewDict::default();
            new_7.put(text("epoch"), epoch.get());
            new_7.done()
        })
        .await
    })
}

/// `persistence.sqlite.workers._gateway:lose_admission_worker`
fn lose_admission_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let row = locals.shared("row");
        let scope = locals.shared("scope");
        let write = world.closure(
            "persistence.sqlite.workers._gateway:lose_admission_worker.<locals>.write",
            &[],
            lose_admission_worker_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("row", &row), ("scope", &scope)],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._gateway:lose_admission_worker.<locals>.write`
fn lose_admission_worker_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.shared("row");
        let scope = locals.shared("scope");
        call(
            world,
            "persistence.sqlite.workers._gateway:_epoch",
            Args::new([
                conn.clone(),
                item(world, &scope.get(), &text("epoch")).await?,
            ]),
        )
        .await?;
        let current = call(
            world,
            "persistence.sqlite.workers._gateway:_admission",
            Args::new([
                conn.clone(),
                item(world, &row.get(), &text("admission_id")).await?,
            ]),
        )
        .await?;
        if (!equal(
            world,
            &item(world, &current, &text("status")).await?,
            &text("started"),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &current, &text("owner_epoch")).await?,
                &item(world, &scope.get(), &text("epoch")).await?,
            )
            .await?)
            || (!equal(
                world,
                &item(world, &current, &text("generation")).await?,
                &item(world, &scope.get(), &text("generation")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        let worker = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM worker_executions WHERE execution_id=?"),
                            Val::tuple([item(world, &scope.get(), &text("execution_id")).await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if worker.is_none()
            || (!equal(
                world,
                &item(world, &worker, &text("generation")).await?,
                &item(world, &scope.get(), &text("generation")).await?,
            )
            .await?)
            || (!equal(
                world,
                &item(world, &worker, &text("owner_epoch")).await?,
                &item(world, &scope.get(), &text("epoch")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:hold_unverified_loss",
                    Args::new([
                        conn.clone(),
                        item(world, &scope.get(), &text("execution_id")).await?,
                    ])
                    .with(
                        "require_exit",
                        item(world, &scope.get(), &text("require_exit")).await?,
                    )
                    .with(
                        "stop_generation",
                        item(world, &scope.get(), &text("stop_generation")).await?,
                    ),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE worker_executions SET status='terminal' WHERE execution_id=?"),
                        Val::tuple([item(world, &scope.get(), &text("execution_id")).await?]),
                    ]),
                )
                .await?;
            call(
                world,
                "persistence.sqlite.workers._gateway:compact_terminal_receipts",
                Args::new([
                    conn.clone(),
                    item(world, &scope.get(), &text("execution_id")).await?,
                ]),
            )
            .await?;
        }
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.workers._gateway:_execution_rows",
                Args::new([conn.clone(), current.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let member = thing_2;
            world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='unknown' WHERE admission_id=? AND status='started'"), Val::tuple([item(world, &member, &text("admission_id")).await?])])).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                    Val::tuple([item(world, &current, &text("target_session_id")).await?]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._gateway:reserve_child_execution`
fn reserve_child_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let identity = locals.take("identity");
        let principal = locals.take("principal");
        let limits = locals.take("limits");
        let mut refused = locals.take("refused");
        let new_session_id = world
            .look_up("session_rules.session_ids:new_session_id")
            .await?;
        let secret = if world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&payload, "get", Args::new([text("secret")]))
                .await?
        } else {
            Val::None
        };
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("secret")]).await?,
        )
        .await?)
            || !(world
                .is_instance(&secret, &world.name("builtins:str")?)
                .await?)
            || !('compare: {
                let side_3 = Val::Int(16);
                let side_1 = call(world, "builtins:len", Args::new([secret.clone()])).await?;
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = Val::Int(256);
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let [part_4, part_5] = unpack(world, &limits).await?;
        let max_children = part_4;
        let max_depth = part_5;
        let prefix = op(
            world,
            Op::Add,
            &execution_id,
            &world
                .look_up("persistence.sqlite.workers._gateway:CHILD_SEPARATOR")
                .await?,
        )
        .await?;
        let live = item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT COUNT(*) FROM worker_executions WHERE execution_id>=? AND execution_id<? AND instr(substr(execution_id,?),'/')=0 AND status!='terminal'"), Val::tuple({ let mut all_6 = Vec::new();
all_6.extend(world.items(&call(world, "persistence.sqlite.workers._gateway:descendant_range", Args::new([execution_id.clone()])).await?).await?);
all_6.push(op(world, Op::Add, &call(world, "builtins:len", Args::new([prefix.clone()])).await?, &Val::Int(1)).await?);
all_6 })])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?;
        if refused.is_none()
            && (ordered(
                world,
                &world
                    .call(
                        &prefix,
                        "count",
                        Args::new([world
                            .look_up("persistence.sqlite.workers._gateway:CHILD_SEPARATOR")
                            .await?]),
                    )
                    .await?,
                &max_depth,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            refused = text("delegation_depth_exceeded");
        }
        if refused.is_none()
            && (ordered(world, &live, &max_children, std::cmp::Ordering::is_ge).await?)
        {
            refused = text("delegation_capacity");
        }
        if !refused.is_none() {
            return Ok({
                let new_7 = NewDict::default();
                new_7.put(text("refused"), refused.clone());
                new_7.done()
            });
        }
        let parent = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT profile_name FROM sessions WHERE id=?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let [part_8, part_9] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&new_session_id, "__call__", Args::default())
                    .await?,
                op(
                    world,
                    Op::Add,
                    &prefix,
                    &call(world, "secrets:token_hex", Args::new([Val::Int(8)])).await?,
                )
                .await?,
            ]),
        )
        .await?;
        let child_sid = part_8;
        let child_eid = part_9;
        let insert_session_row_in_transaction = world.look_up("persistence.sqlite.conversation._store.worker_lifecycle:insert_session_row_in_transaction").await?;
        world
            .call(
                &insert_session_row_in_transaction,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    child_sid.clone(),
                    text("subagent"),
                ])
                .with("model_config", {
                    let new_10 = NewDict::default();
                    new_10.put(text("_delegate_from"), session_id.clone());
                    new_10.done()
                })
                .with("parent_session_id", session_id.clone())
                .with(
                    "profile_name",
                    item(world, &parent, &text("profile_name")).await?,
                ),
            )
            .await?;
        let scope = call(
            world,
            "builtins:dict",
            Args::new([identity.clone()])
                .with("session_id", child_sid.clone())
                .with("execution_id", child_eid.clone())
                .with("generation", Val::Int(0))
                .with("secret", secret.clone()),
        )
        .await?;
        let claim = call(
            world,
            "persistence.sqlite.workers._gateway:admission_fingerprint",
            Args::default()
                .with("canonical_target", child_sid.clone())
                .with(
                    "payload",
                    op(world, Op::Or, &scope, &{
                        let new_11 = NewDict::default();
                        new_11.put(text("principal"), principal.clone());
                        new_11.done()
                    })
                    .await?,
                ),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO worker_executions(execution_id,session_id,kind,owner_epoch,generation,status,adoption_digest) VALUES(?,?,'child',?,0,'running',?)"), Val::tuple([child_eid.clone(), child_sid.clone(), epoch.clone(), call(world, "persistence.sqlite.workers._gateway:_secret_digest", Args::new([claim.clone()])).await?])])).await?;
        Ok({
            let new_12 = NewDict::default();
            new_12.put(text("child"), {
                let new_13 = NewDict::default();
                new_13.put(text("session_id"), child_sid.clone());
                new_13.put(text("execution_id"), child_eid.clone());
                new_13.put(text("generation"), Val::Int(0));
                new_13.done()
            });
            new_12.done()
        })
    })
}

/// `persistence.sqlite.workers._gateway:reserve_child`
fn reserve_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let payload = locals.take("payload");
        let identity = locals.take("identity");
        let principal = locals.take("principal");
        let limits = locals.take("limits");
        let refused = locals.take("refused");
        let handler = call(
            world,
            "persistence.sqlite.workers._gateway:partial",
            Args::new([world
                .look_up("persistence.sqlite.workers._gateway:reserve_child_execution")
                .await?])
            .with("epoch", epoch.clone())
            .with("execution_id", execution_id.clone())
            .with("identity", identity.clone())
            .with("principal", principal.clone())
            .with("limits", limits.clone())
            .with("refused", refused.clone()),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._gateway:apply_worker_receipt",
            Args::new([holder.clone()])
                .with("epoch", epoch.clone())
                .with("execution_id", execution_id.clone())
                .with("session_id", session_id.clone())
                .with("generation", generation.clone())
                .with("sequence", sequence.clone())
                .with("operation", text("child.reserve"))
                .with("payload", payload.clone())
                .with("handlers", {
                    let new_1 = NewDict::default();
                    new_1.put(text("child.reserve"), handler.clone());
                    new_1.done()
                }),
        )
        .await
    })
}

/// `persistence.sqlite.workers._gateway:execution_session`
fn execution_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let execution_id = locals.take("execution_id");
        if !world.is_true(&execution_id).await? {
            return Ok(Val::None);
        }
        let mut row = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text(
                                    "SELECT session_id FROM worker_executions WHERE execution_id=?",
                                ),
                                Val::tuple([execution_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.workers._gateway:has_live_worker`
fn has_live_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &holder,
                    "_read_all",
                    Args::new([text(
                        "SELECT 1 FROM worker_executions WHERE status != 'terminal' LIMIT 1",
                    )]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._gateway:_shape`
fn shape(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let keys = locals.take("keys");
        if !(world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                &call(world, "builtins:set", Args::new([keys.clone()])).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._gateway:_text`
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
                &Val::Int(512),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._gateway:_number`
fn number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if (!contains(
            world,
            &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
            &call(world, "builtins:type", Args::new([value.clone()])).await?,
        )
        .await?)
            || !(world
                .is_true(&call(world, "math:isfinite", Args::new([value.clone()])).await?)
                .await?)
            || (ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._gateway:_owned`
fn owned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let execution_id = locals.take("execution_id");
        let delegation_id = locals.take("delegation_id");
        call(
            world,
            "persistence.sqlite.workers._gateway:_text",
            Args::new([delegation_id.clone()]),
        )
        .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM async_delegations WHERE delegation_id=?"),
                            Val::tuple([delegation_id.clone()]),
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
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        if (!equal(
            world,
            &item(world, &row, &text("parent_session_id")).await?,
            &session_id,
        )
        .await?)
            || (!equal(
                world,
                &item(world, &row, &text("owner_execution_id")).await?,
                &execution_id,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.workers._gateway:_dispatch`
fn dispatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let execution_id = locals.take("execution_id");
        let worker_pid = locals.take("worker_pid");
        let owner_started_at = locals.take("owner_started_at");
        let probe_refused = locals.take("probe_refused");
        let units = call(
            world,
            "persistence.sqlite.workers._gateway:dispatch_units",
            Args::new([payload.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._gateway:_number",
            Args::new([item(world, &payload, &text("dispatched_at")).await?]),
        )
        .await?;
        let session = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT source,session_key FROM sessions WHERE id=?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if session.is_none()
            || (!contains(
                world,
                &world
                    .look_up("persistence.sqlite.workers._gateway:DELEGATION_ORIGIN_SOURCES")
                    .await?,
                &item(world, &session, &text("source")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("unsupported_producer")]),
                )
                .await?,
            )
            .await);
        }
        if (!equal(
            world,
            &item(world, &payload, &text("parent_session_id")).await?,
            &session_id,
        )
        .await?)
            || (!equal(
                world,
                &item(world, &payload, &text("session_key")).await?,
                &{
                    let first_1 = item(world, &session, &text("session_key")).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
            )
            .await?)
            || (!contains(
                world,
                &Val::tuple([text(""), session_id.clone()]),
                &item(world, &payload, &text("origin_ui_session_id")).await?,
            )
            .await?)
            || (!contains(
                world,
                &Val::tuple([text(""), session_id.clone()]),
                &item(world, &payload, &text("origin_session_id")).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let mut each_2 = Each::of(world, &units).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let did = thing_3;
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text(
                                            "SELECT 1 FROM async_delegations WHERE delegation_id=?",
                                        ),
                                        Val::tuple([did.clone()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                if world
                    .is_true(
                        &world
                            .call(&payload, "get", Args::new([text("refusal_receipt")]))
                            .await?,
                    )
                    .await?
                    && probe_refused.is_none()
                {
                    return Ok({
                        let new_4 = NewDict::default();
                        new_4.put(text("refused"), text("admission_conflict"));
                        new_4.done()
                    });
                }
                call(
                    world,
                    "persistence.sqlite.workers._gateway:_owned",
                    Args::new([
                        conn.clone(),
                        session_id.clone(),
                        execution_id.clone(),
                        did.clone(),
                    ]),
                )
                .await?;
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._gateway:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !probe_refused.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([probe_refused.clone()]),
                )
                .await?,
            )
            .await);
        }
        let mut done_5 = block(async {
            call(
                world,
                "persistence.sqlite.workers._gateway:reserve_report_slot",
                Args::new([conn.clone(), units.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &world
                    .look_up("persistence.sqlite.workers._gateway:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_6.clone());
                done_5 = block(async {
                    return Ok(Flow::Return({
                        let new_7 = NewDict::default();
                        new_7.put(text("refused"), world.get(&exc, "reason").await?);
                        new_7.done()
                    }));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let now = call(world, "time:time", Args::default()).await?;
        world.call(&conn, "executemany", Args::new([text("INSERT INTO async_delegations\n        (delegation_id,origin_session,origin_ui_session_id,parent_session_id,state,dispatched_at,\n         updated_at,owner_pid,owner_started_at,task_json,origin_session_id,owner_execution_id)\n        VALUES(?,?,?,?,'running',?,?,?,?,?,?,?)"), list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.call(&units, "items", Args::default()).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let [part_11, part_12] = unpack(world, &thing_10).await?;
let did_2 = part_11;
let task = part_12;
all_8.push(Val::tuple([did_2.clone(), item(world, &payload, &text("session_key")).await?, item(world, &payload, &text("origin_ui_session_id")).await?, session_id.clone(), item(world, &payload, &text("dispatched_at")).await?, now.clone(), worker_pid.clone(), owner_started_at.clone(), call(world, "json:dumps", Args::new([task.clone()])).await?, item(world, &payload, &text("origin_session_id")).await?, execution_id.clone()]));
}
all_8 })])).await?;
        Ok({
            let new_13 = NewDict::default();
            new_13.put(text("value"), Val::None);
            new_13.done()
        })
    })
}

/// `persistence.sqlite.workers._gateway:_complete`
fn complete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let execution_id = locals.take("execution_id");
        call(
            world,
            "persistence.sqlite.workers._gateway:_shape",
            Args::new([
                payload.clone(),
                op(
                    world,
                    Op::Or,
                    &set(world, vec![text("event"), text("result")]).await?,
                    &if contains(world, &payload, &text("delivery")).await? {
                        set(world, vec![text("delivery")]).await?
                    } else {
                        call(world, "builtins:set", Args::default()).await?
                    },
                )
                .await?,
            ]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &payload, &text("event")).await?,
                world
                    .call(
                        &payload,
                        "get",
                        Args::new([text("delivery"), text("pending")]),
                    )
                    .await?,
            ]),
        )
        .await?;
        let event = part_1;
        let delivery = part_2;
        if (!contains(
            world,
            &world
                .look_up("persistence.sqlite.workers._gateway:COMPLETION_DELIVERIES")
                .await?,
            &delivery,
        )
        .await?)
            || !(world
                .is_instance(&event, &world.name("builtins:dict")?)
                .await?)
            || world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([event.clone()])).await?,
                        &world
                            .look_up("persistence.sqlite.workers._gateway:DELEGATION_EVENT_KEYS")
                            .await?,
                    )
                    .await?,
                )
                .await?
            || !(world
                .is_instance(
                    &item(world, &payload, &text("result")).await?,
                    &world.name("builtins:dict")?,
                )
                .await?)
            || (!equal(
                world,
                &world.call(&event, "get", Args::new([text("type")])).await?,
                &text("async_delegation"),
            )
            .await?)
            || (!contains(
                world,
                &world
                    .look_up("persistence.sqlite.workers._gateway:DELEGATION_COMPLETION_STATUSES")
                    .await?,
                &world
                    .call(&event, "get", Args::new([text("status")]))
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let row = call(
            world,
            "persistence.sqlite.workers._gateway:_owned",
            Args::new([
                conn.clone(),
                session_id.clone(),
                execution_id.clone(),
                world
                    .call(&event, "get", Args::new([text("delegation_id")]))
                    .await?,
            ]),
        )
        .await?;
        if {
            let mut found_3 = false;
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.workers._gateway:_ROUTE")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let key = part_7;
                let column = part_8;
                if !equal(
                    world,
                    &world
                        .call(&event, "get", Args::new([key.clone(), text("")]))
                        .await?,
                    &{
                        let first_9 = item(world, &row, &column).await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            text("")
                        }
                    },
                )
                .await?
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.workers._gateway:_number",
            Args::new([world
                .call(&event, "get", Args::new([text("completed_at")]))
                .await?]),
        )
        .await?;
        if !equal(
            world,
            &item(world, &row, &text("state")).await?,
            &text("running"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET state=?,completed_at=?,updated_at=?,event_json=?,result_json=?,\n        delivery_state=? WHERE delegation_id=?"), Val::tuple([item(world, &event, &text("status")).await?, item(world, &event, &text("completed_at")).await?, call(world, "time:time", Args::default()).await?, call(world, "json:dumps", Args::new([event.clone()])).await?, call(world, "json:dumps", Args::new([item(world, &payload, &text("result")).await?])).await?, delivery.clone(), item(world, &event, &text("delegation_id")).await?])])).await?;
        Ok({
            let new_10 = NewDict::default();
            new_10.put(text("value"), Val::None);
            new_10.done()
        })
    })
}

/// `persistence.sqlite.workers._gateway:_child`
fn child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let execution_id = locals.take("execution_id");
        call(
            world,
            "persistence.sqlite.workers._gateway:_shape",
            Args::new([
                payload.clone(),
                set(world, vec![text("delegation_id"), text("entry")]).await?,
            ]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.workers._gateway:_owned",
            Args::new([
                conn.clone(),
                session_id.clone(),
                execution_id.clone(),
                item(world, &payload, &text("delegation_id")).await?,
            ]),
        )
        .await?;
        let entry = item(world, &payload, &text("entry")).await?;
        if !(world
            .is_instance(&entry, &world.name("builtins:dict")?)
            .await?)
            || (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world
                        .call(&entry, "get", Args::new([text("task_index")]))
                        .await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            ))
            || (ordered(
                world,
                &item(world, &entry, &text("task_index")).await?,
                &Val::Int(0),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
            world,
            &item(world, &row, &text("state")).await?,
            &text("running"),
        )
        .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("value"), Val::None);
                new_1.done()
            });
        }
        let previous = call(
            world,
            "json:loads",
            Args::new([{
                let first_2 = item(world, &row, &text("result_json")).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("{}")
                }
            }]),
        )
        .await?;
        let results = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(&previous, "get", Args::new([text("results"), list(vec![])]))
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let item_ = thing_5;
                if !(!equal(
                    world,
                    &world
                        .call(&item_, "get", Args::new([text("task_index")]))
                        .await?,
                    &item(world, &entry, &text("task_index")).await?,
                )
                .await?)
                {
                    continue;
                }
                all_3.push(item_.clone());
            }
            all_3
        });
        world
            .call(&results, "append", Args::new([entry.clone()]))
            .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE async_delegations SET result_json=?,updated_at=? WHERE delegation_id=?"), Val::tuple([call(world, "json:dumps", Args::new([{ let new_6 = NewDict::default();
new_6.put(text("results"), results.clone());
new_6.put(text("partial"), Val::Bool(true));
new_6.done() }])).await?, call(world, "time:time", Args::default()).await?, item(world, &payload, &text("delegation_id")).await?])])).await?;
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("value"), Val::None);
            new_7.done()
        })
    })
}

/// `persistence.sqlite.workers._gateway:_read`
fn read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let execution_id = locals.take("execution_id");
        call(
            world,
            "persistence.sqlite.workers._gateway:_shape",
            Args::new([
                payload.clone(),
                set(world, vec![text("delegation_id")]).await?,
            ]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.workers._gateway:_owned",
            Args::new([
                conn.clone(),
                session_id.clone(),
                execution_id.clone(),
                item(world, &payload, &text("delegation_id")).await?,
            ]),
        )
        .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("value"),
                op(
                    world,
                    Op::Or,
                    &{
                        let new_2 = NewDict::default();
                        let mut each_3 = Each::of(
                            world,
                            &Val::tuple([
                                text("delegation_id"),
                                text("origin_session"),
                                text("state"),
                                text("dispatched_at"),
                                text("completed_at"),
                                text("delivery_state"),
                                text("delivery_attempts"),
                                text("origin_session_id"),
                            ]),
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let key = thing_4;
                            new_2.put(key.clone(), item(world, &row, &key).await?);
                        }
                        new_2.done()
                    },
                    &{
                        let new_5 = NewDict::default();
                        new_5.put(
                            text("result"),
                            if world
                                .is_true(&item(world, &row, &text("result_json")).await?)
                                .await?
                            {
                                call(
                                    world,
                                    "json:loads",
                                    Args::new([item(world, &row, &text("result_json")).await?]),
                                )
                                .await?
                            } else {
                                Val::None
                            },
                        );
                        new_5.done()
                    },
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._gateway:_claim`
fn claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let execution_id = locals.take("execution_id");
        call(
            world,
            "persistence.sqlite.workers._gateway:_shape",
            Args::new([
                payload.clone(),
                set(world, vec![text("delegation_id"), text("claim_id")]).await?,
            ]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.workers._gateway:_owned",
            Args::new([
                conn.clone(),
                session_id.clone(),
                execution_id.clone(),
                item(world, &payload, &text("delegation_id")).await?,
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._gateway:_text",
            Args::new([item(world, &payload, &text("claim_id")).await?]),
        )
        .await?;
        let now = call(world, "time:time", Args::default()).await?;
        if equal(
            world,
            &item(world, &row, &text("state")).await?,
            &text("running"),
        )
        .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("value"), Val::Bool(false));
                new_1.done()
            });
        }
        Ok({
            let new_2 = NewDict::default();
            new_2.put(
                text("value"),
                call(
                    world,
                    "persistence.sqlite.workers._gateway:_claim_pending_delivery",
                    Args::new([
                        conn.clone(),
                        item(world, &payload, &text("delegation_id")).await?,
                        item(world, &payload, &text("claim_id")).await?,
                        item(world, &row, &text("delivery_attempts")).await?,
                        now.clone(),
                    ]),
                )
                .await?,
            );
            new_2.done()
        })
    })
}

/// `persistence.sqlite.workers._gateway:_delivery`
fn delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let execution_id = locals.take("execution_id");
        let action = locals.take("action");
        call(
            world,
            "persistence.sqlite.workers._gateway:_shape",
            Args::new([
                payload.clone(),
                set(world, vec![text("delegation_id"), text("claim_id")]).await?,
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._gateway:_owned",
            Args::new([
                conn.clone(),
                session_id.clone(),
                execution_id.clone(),
                item(world, &payload, &text("delegation_id")).await?,
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._gateway:_text",
            Args::new([item(world, &payload, &text("claim_id")).await?]),
        )
        .await?;
        let changed = world.get(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("UPDATE async_delegations SET "), &item(world, &world.look_up("persistence.sqlite.workers._gateway:_DELIVERY_UPDATES").await?, &action).await?).await?, &text(",updated_at=:now,delivery_claim=NULL,delivery_claimed_at=NULL WHERE delegation_id=:delegation_id AND delivery_state='pending' AND delivery_claim=:claim_id")).await?, op(world, Op::Or, &payload, &{ let new_1 = NewDict::default();
new_1.put(text("now"), call(world, "time:time", Args::default()).await?);
new_1.put(text("cap"), world.look_up("persistence.sqlite.workers._gateway:DELEGATION_MAX_DELIVERY_ATTEMPTS").await?);
new_1.done() }).await?])).await?, "rowcount").await?;
        Ok({
            let new_2 = NewDict::default();
            new_2.put(
                text("value"),
                Val::Bool(equal(world, &changed, &Val::Int(1)).await?),
            );
            new_2.done()
        })
    })
}

/// `persistence.sqlite.workers._gateway:_unscheduled`
fn unscheduled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let execution_id = locals.take("execution_id");
        call(
            world,
            "persistence.sqlite.workers._gateway:_shape",
            Args::new([
                payload.clone(),
                set(world, vec![text("delegation_id")]).await?,
            ]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.workers._gateway:_owned",
            Args::new([
                conn.clone(),
                session_id.clone(),
                execution_id.clone(),
                item(world, &payload, &text("delegation_id")).await?,
            ]),
        )
        .await?;
        if (!equal(
            world,
            &item(world, &row, &text("state")).await?,
            &text("running"),
        )
        .await?)
            || (!item(world, &row, &text("result_json")).await?.is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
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
                    text("DELETE FROM async_delegations WHERE delegation_id=?"),
                    Val::tuple([item(world, &payload, &text("delegation_id")).await?]),
                ]),
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("value"), Val::None);
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._gateway:worker_delegation_handlers`
fn worker_delegation_handlers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        let owner_started_at = locals.take("owner_started_at");
        let probe_refused = locals.take("probe_refused");
        call(
            world,
            "persistence.sqlite.workers._gateway:_text",
            Args::new([execution_id.clone()]),
        )
        .await?;
        if (!is_same(
            &call(world, "builtins:type", Args::new([worker_pid.clone()])).await?,
            &world.name("builtins:int")?,
        )) || (ordered(world, &worker_pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._gateway:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.workers._gateway:_number",
            Args::new([worker_birth.clone()]),
        )
        .await?;
        let handlers = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let new_4 = NewDict::default();
                            new_4.put(
                                text("complete"),
                                world
                                    .look_up("persistence.sqlite.workers._gateway:_complete")
                                    .await?,
                            );
                            new_4.put(
                                text("child"),
                                world
                                    .look_up("persistence.sqlite.workers._gateway:_child")
                                    .await?,
                            );
                            new_4.put(
                                text("read"),
                                world
                                    .look_up("persistence.sqlite.workers._gateway:_read")
                                    .await?,
                            );
                            new_4.put(
                                text("claim"),
                                world
                                    .look_up("persistence.sqlite.workers._gateway:_claim")
                                    .await?,
                            );
                            new_4.put(
                                text("unscheduled"),
                                world
                                    .look_up("persistence.sqlite.workers._gateway:_unscheduled")
                                    .await?,
                            );
                            new_4.done()
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_3).await?;
                let name = part_5;
                let fn_ = part_6;
                new_1.put(
                    name.clone(),
                    call(
                        world,
                        "persistence.sqlite.workers._gateway:partial",
                        Args::new([fn_.clone()]).with("execution_id", execution_id.clone()),
                    )
                    .await?,
                );
            }
            new_1.done()
        };
        put_item(
            world,
            &handlers,
            &text("dispatch"),
            call(
                world,
                "persistence.sqlite.workers._gateway:partial",
                Args::new([world
                    .look_up("persistence.sqlite.workers._gateway:_dispatch")
                    .await?])
                .with("execution_id", execution_id.clone())
                .with("worker_pid", worker_pid.clone())
                .with("owner_started_at", owner_started_at.clone())
                .with("probe_refused", probe_refused.clone()),
            )
            .await?,
        )
        .await?;
        world
            .call(
                &handlers,
                "update",
                Args::new([{
                    let new_7 = NewDict::default();
                    let mut each_8 = Each::of(
                        world,
                        &world
                            .look_up("persistence.sqlite.workers._gateway:_DELIVERY_UPDATES")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let name = thing_9;
                        new_7.put(
                            name.clone(),
                            call(
                                world,
                                "persistence.sqlite.workers._gateway:partial",
                                Args::new([world
                                    .look_up("persistence.sqlite.workers._gateway:_delivery")
                                    .await?])
                                .with("execution_id", execution_id.clone())
                                .with("action", name.clone()),
                            )
                            .await?,
                        );
                    }
                    new_7.done()
                }]),
            )
            .await?;
        Ok({
            let new_10 = NewDict::default();
            let mut each_11 = Each::of(
                world,
                &world.call(&handlers, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                let name = part_13;
                let handler = part_14;
                new_10.put(
                    op(world, Op::Add, &text("delegation."), &name).await?,
                    handler.clone(),
                );
            }
            new_10.done()
        })
    })
}

/// `persistence.sqlite.workers._gateway:persist_worker_delegation`
fn persist_worker_delegation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.take("epoch");
        let execution_id = locals.take("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let worker_pid = locals.take("worker_pid");
        let worker_birth = locals.take("worker_birth");
        let owner_started_at = locals.take("owner_started_at");
        let probe_refused = locals.take("probe_refused");
        let handlers = call(
            world,
            "persistence.sqlite.workers._gateway:worker_delegation_handlers",
            Args::new([
                execution_id.clone(),
                worker_pid.clone(),
                worker_birth.clone(),
                owner_started_at.clone(),
                probe_refused.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._gateway:apply_worker_receipt",
            Args::new([holder.clone()])
                .with("epoch", epoch.clone())
                .with("execution_id", execution_id.clone())
                .with("session_id", session_id.clone())
                .with("generation", generation.clone())
                .with("sequence", sequence.clone())
                .with("operation", operation.clone())
                .with("payload", payload.clone())
                .with("handlers", handlers.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.workers._gateway:pending_delegation_event`
fn pending_delegation_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let execution_id = locals.take("execution_id");
        let delegation_id = locals.take("delegation_id");
        let mut event = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            let row = call(
                world,
                "persistence.sqlite.workers._gateway:_owned",
                Args::new([
                    conn.clone(),
                    session_id.clone(),
                    execution_id.clone(),
                    delegation_id.clone(),
                ]),
            )
            .await?;
            let pending = Val::Bool(
                (equal(
                    world,
                    &item(world, &row, &text("delivery_state")).await?,
                    &text("pending"),
                )
                .await?)
                    && (!item(world, &row, &text("event_json")).await?.is_none()),
            );
            event = if world.is_true(&pending).await? {
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("event_json")).await?]),
                )
                .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(event.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.workers._gateway:verify_claim",
        verify_claim
    ),
    code!(
        "persistence.sqlite.workers._gateway:reserve_admission_worker",
        reserve_admission_worker
    ),
    code!(
        "persistence.sqlite.workers._gateway:reserve_admission_worker.<locals>.write",
        reserve_admission_worker_write
    ),
    code!(
        "persistence.sqlite.workers._gateway:lose_admission_worker",
        lose_admission_worker
    ),
    code!(
        "persistence.sqlite.workers._gateway:lose_admission_worker.<locals>.write",
        lose_admission_worker_write
    ),
    code!(
        "persistence.sqlite.workers._gateway:reserve_child_execution",
        reserve_child_execution
    ),
    code!(
        "persistence.sqlite.workers._gateway:reserve_child",
        reserve_child
    ),
    code!(
        "persistence.sqlite.workers._gateway:execution_session",
        execution_session
    ),
    code!(
        "persistence.sqlite.workers._gateway:has_live_worker",
        has_live_worker
    ),
    code!("persistence.sqlite.workers._gateway:_shape", shape),
    code!("persistence.sqlite.workers._gateway:_text", text_),
    code!("persistence.sqlite.workers._gateway:_number", number),
    code!("persistence.sqlite.workers._gateway:_owned", owned),
    code!("persistence.sqlite.workers._gateway:_dispatch", dispatch),
    code!("persistence.sqlite.workers._gateway:_complete", complete),
    code!("persistence.sqlite.workers._gateway:_child", child),
    code!("persistence.sqlite.workers._gateway:_read", read),
    code!("persistence.sqlite.workers._gateway:_claim", claim),
    code!("persistence.sqlite.workers._gateway:_delivery", delivery),
    code!(
        "persistence.sqlite.workers._gateway:_unscheduled",
        unscheduled
    ),
    code!(
        "persistence.sqlite.workers._gateway:worker_delegation_handlers",
        worker_delegation_handlers
    ),
    code!(
        "persistence.sqlite.workers._gateway:persist_worker_delegation",
        persist_worker_delegation
    ),
    code!(
        "persistence.sqlite.workers._gateway:pending_delegation_event",
        pending_delegation_event
    ),
];
