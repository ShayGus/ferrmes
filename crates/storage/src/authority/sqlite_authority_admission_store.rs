//! `persistence.sqlite.authority._admission_store` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._admission_store:admit_session_input`
fn admit_session_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let principal_id = locals.shared("principal_id");
        let session_id = locals.shared("session_id");
        let request_id = locals.shared("request_id");
        let payload = locals.take("payload");
        let intent = locals.shared("intent");
        let gate = locals.shared("gate");
        let replaces = locals.shared("replaces");
        let supersedes = locals.shared("supersedes");
        let api_target = locals.shared("api_target");
        let rewrite = locals.shared("rewrite");
        let hosted = locals.shared("hosted");
        let fold = locals.shared("fold");
        let resumes_hold = locals.shared("resumes_hold");
        let inherits_hold_from = locals.shared("inherits_hold_from");
        let hold_result = locals.shared("hold_result");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([principal_id.get(), session_id.get(), request_id.get()]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            call(
                world,
                "persistence.sqlite.authority._admission_store:_text",
                Args::new([value.clone()]),
            )
            .await?;
        }
        if !contains(
            world,
            &Val::tuple([text("queue"), text("steer"), text("redirect")]),
            &intent.get(),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let stored_payload = Shared::of(
            call(
                world,
                "persistence.sqlite.authority._admission_store:_sqlite_payload_json",
                Args::new([payload.clone()]),
            )
            .await?,
        );
        if !hold_result.get().is_none() {
            let value_3 = Val::Bool(false);
            let new_4 = value_3.clone();
            world.set(&hold_result.get(), "held", new_4).await?;
            let new_5 = value_3.clone();
            world.set(&hold_result.get(), "kept", new_5).await?;
        }
        let retired = call(
            world,
            "persistence.sqlite.authority._admission_store:retry_terminal_admission",
            Args::new([holder.get()])
                .with("epoch", epoch.get())
                .with("principal_id", principal_id.get())
                .with("session_id", session_id.get())
                .with("request_id", request_id.get())
                .with("payload", payload.clone())
                .with("intent", intent.get()),
        )
        .await?;
        if !retired.is_none() {
            return Ok(Val::tuple([retired.clone(), Val::Bool(false)]));
        }
        let digest = Shared::of(
            call(
                world,
                "persistence.sqlite.authority._admission_store:admission_fingerprint",
                Args::default()
                    .with("canonical_target", session_id.get())
                    .with("payload", {
                        let new_6 = NewDict::default();
                        new_6.put(
                            text("input"),
                            call(
                                world,
                                "persistence.sqlite.authority._admission_store:retry_input",
                                Args::new([call(
                                    world,
                                    "json:loads",
                                    Args::new([stored_payload.get()]),
                                )
                                .await?]),
                            )
                            .await?,
                        );
                        new_6.put(text("intent"), intent.get());
                        new_6.done()
                    }),
            )
            .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:admit_session_input.<locals>.write",
            &[],
            admit_session_input_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("api_target", &api_target),
                ("digest", &digest),
                ("epoch", &epoch),
                ("fold", &fold),
                ("gate", &gate),
                ("hold_result", &hold_result),
                ("holder", &holder),
                ("hosted", &hosted),
                ("inherits_hold_from", &inherits_hold_from),
                ("intent", &intent),
                ("principal_id", &principal_id),
                ("replaces", &replaces),
                ("request_id", &request_id),
                ("resumes_hold", &resumes_hold),
                ("rewrite", &rewrite),
                ("session_id", &session_id),
                ("stored_payload", &stored_payload),
                ("supersedes", &supersedes),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:admit_session_input.<locals>.write`
fn admit_session_input_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let api_target = locals.shared("api_target");
        let digest = locals.shared("digest");
        let epoch = locals.shared("epoch");
        let fold = locals.shared("fold");
        let gate = locals.shared("gate");
        let hold_result = locals.shared("hold_result");
        let holder = locals.shared("holder");
        let hosted = locals.shared("hosted");
        let inherits_hold_from = locals.shared("inherits_hold_from");
        let intent = locals.shared("intent");
        let principal_id = locals.shared("principal_id");
        let replaces = locals.shared("replaces");
        let request_id = locals.shared("request_id");
        let resumes_hold = locals.shared("resumes_hold");
        let rewrite = locals.shared("rewrite");
        let session_id = locals.shared("session_id");
        let stored_payload = locals.shared("stored_payload");
        let supersedes = locals.shared("supersedes");
        if !hold_result.get().is_none() {
            let value_1 = Val::Bool(false);
            let new_2 = value_1.clone();
            world.set(&hold_result.get(), "held", new_2).await?;
            let new_3 = value_1.clone();
            world.set(&hold_result.get(), "kept", new_3).await?;
        }
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_session",
            Args::new([conn.clone(), session_id.get()]),
        )
        .await?;
        let old = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM session_admissions\n            WHERE principal_id=? AND target_session_id=? AND request_id=?"), Val::tuple([principal_id.get(), session_id.get(), request_id.get()])])).await?, "fetchone", Args::default()).await?;
        if !old.is_none() {
            if !equal(
                world,
                &item(world, &old, &text("payload_digest")).await?,
                &digest.get(),
            )
            .await?
            {
                return Err(raised(world, &call(world, "persistence.sqlite.authority._admission_store:AuthorityRefusal", Args::new([text("admission_conflict")]).all_named(&world.look_up("persistence.sqlite.authority._admission_store:ADMITTED_REQUEST_CONFLICT").await?, world).await?).await?).await);
            }
            if !replaces.get().is_none() {
                call(
                    world,
                    "persistence.sqlite.authority._admission_store:check_replaced_input",
                    Args::new([
                        conn.clone(),
                        world.get(&replaces.get(), "admission_id").await?,
                        call(
                            world,
                            "persistence.sqlite.authority._admission_store:replacement_binding",
                            Args::new([principal_id.get(), session_id.get(), request_id.get()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            }
            return Ok(Val::tuple([
                call(
                    world,
                    "persistence.sqlite.authority._admission_store:_row",
                    Args::new([old.clone()]),
                )
                .await?,
                Val::Bool(false),
            ]));
        }
        let queued = item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT COUNT(*) FROM session_admissions WHERE target_session_id=?\n            AND status='queued' "), Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?;
        if ordered(
            world,
            &queued,
            &world
                .look_up("persistence.sqlite.authority._admission_store:ADMISSION_QUEUE_MAX")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world.call(&world.look_up("persistence.sqlite.authority._admission_store:logger").await?, "warning", Args::new([text("Admission refused (queue_full) for session %s: %d/%d queued (principal=%s)"), session_id.get(), queued.clone(), world.look_up("persistence.sqlite.authority._admission_store:ADMISSION_QUEUE_MAX").await?, principal_id.get()])).await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("queue_full")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.authority._admission_store:raise_gate",
            Args::new([gate.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:authorize_admission",
            Args::new([holder.get(), conn.clone()])
                .with("epoch", epoch.get())
                .with("principal_id", principal_id.get())
                .with("session_id", session_id.get())
                .with("request_id", request_id.get())
                .with("replaces", replaces.get())
                .with("supersedes", supersedes.get())
                .with("api_target", api_target.get())
                .with("rewrite", rewrite.get())
                .with("hosted", hosted.get())
                .with("fold", fold.get()),
        )
        .await?;
        let mut each_4 = Each::of(
            world,
            &Val::tuple([
                {
                    let first_6 = replaces.get();
                    if world.is_true(&first_6).await? {
                        world.get(&replaces.get(), "admission_id").await?
                    } else {
                        first_6
                    }
                },
                supersedes.get(),
                {
                    let first_7 = fold.get();
                    if world.is_true(&first_7).await? {
                        world.get(&fold.get(), "admission_id").await?
                    } else {
                        first_7
                    }
                },
            ]),
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let previous = thing_5;
            if !previous.is_none() {
                call(
                    world,
                    "persistence.sqlite.authority._admission_store:inherit_hold",
                    Args::new([
                        conn.clone(),
                        session_id.get(),
                        previous.clone(),
                        request_id.get(),
                    ]),
                )
                .await?;
            }
        }
        if !inherits_hold_from.get().is_none()
            && (contains(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:held_requests",
                    Args::new([conn.clone(), inherits_hold_from.get()]),
                )
                .await?,
                &request_id.get(),
            )
            .await?)
        {
            call(
                world,
                "persistence.sqlite.authority._admission_store:add_held",
                Args::new([
                    conn.clone(),
                    session_id.get(),
                    Val::tuple([request_id.get()]),
                ]),
            )
            .await?;
        }
        let kept = {
            let first_8 = resumes_hold.get();
            if world.is_true(&first_8).await? {
                call(
                    world,
                    "persistence.sqlite.authority._admission_store:resume_hold",
                    Args::new([conn.clone(), session_id.get()]),
                )
                .await?
            } else {
                first_8
            }
        };
        if !hold_result.get().is_none() {
            let [part_9, part_10] = unpack(
                world,
                &Val::tuple([
                    Val::Bool(
                        contains(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.authority._admission_store:held_requests",
                                Args::new([conn.clone(), session_id.get()]),
                            )
                            .await?,
                            &request_id.get(),
                        )
                        .await?,
                    ),
                    kept.clone(),
                ]),
            )
            .await?;
            let new_11 = part_9;
            world.set(&hold_result.get(), "held", new_11).await?;
            let new_12 = part_10;
            world.set(&hold_result.get(), "kept", new_12).await?;
        }
        let admission_id = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO session_admissions(admission_id,request_id,principal_id,\n            target_session_id,lineage_json,payload_json,payload_digest,intent,status,owner_epoch)\n            VALUES(?,?,?,?,?,?,?,?,'queued',?)"), Val::tuple([admission_id.clone(), request_id.get(), principal_id.get(), session_id.get(), call(world, "json:dumps", Args::new([list(vec![session_id.get()])])).await?, stored_payload.get(), digest.get(), intent.get(), epoch.get()])])).await?;
        Ok(Val::tuple([
            call(
                world,
                "persistence.sqlite.authority._admission_store:_row",
                Args::new([call(
                    world,
                    "persistence.sqlite.authority._admission_store:_admission",
                    Args::new([conn.clone(), admission_id.clone()]),
                )
                .await?]),
            )
            .await?,
            Val::Bool(true),
        ]))
    })
}

/// `persistence.sqlite.authority._admission_store:get_session_admission`
fn get_session_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let admission_id = locals.take("admission_id");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            let row = world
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
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority._admission_store:_row",
                    Args::new([if !row.is_none() {
                        row.clone()
                    } else {
                        call(
                            world,
                            "persistence.sqlite.authority._admission_store:terminal_admission",
                            Args::new([conn.clone(), admission_id.clone()]),
                        )
                        .await?
                    }]),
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

/// `persistence.sqlite.authority._admission_store:find_session_admission`
fn find_session_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
return Ok(Flow::Return(call(world, "persistence.sqlite.authority._admission_store:_row", Args::new([world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM session_admissions WHERE principal_id=? AND target_session_id=? AND request_id=?"), Val::tuple([principal_id.clone(), session_id.clone(), request_id.clone()])])).await?, "fetchone", Args::default()).await?])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_store:list_session_admissions`
fn list_session_admissions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let pending_only = locals.take("pending_only");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            let sql = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &text("SELECT * FROM session_admissions WHERE target_session_id=? "),
                    &if world.is_true(&pending_only).await? {
                        text("AND status IN ('queued','started','unknown') ")
                    } else {
                        text("")
                    },
                )
                .await?,
                &text("ORDER BY seq"),
            )
            .await?;
            return Ok(Flow::Return(list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([sql.clone(), Val::tuple([session_id.clone()])]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    all_4.push(
                        call(
                            world,
                            "persistence.sqlite.authority._admission_store:_row",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    );
                }
                all_4
            })));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_store:latest_session_admission`
fn latest_session_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let payload_marker = locals.take("payload_marker");
        let sql = text(
            "SELECT * FROM session_admissions WHERE target_session_id=? AND status=? ORDER BY seq DESC",
        );
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let cursors = list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.look_up("persistence.sqlite.authority._admission_store:_ADMISSION_STATUSES").await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let status = thing_6;
all_4.push(world.call(&conn, "execute", Args::new([sql.clone(), Val::tuple([session_id.clone(), status.clone()])])).await?);
}
all_4 });
let done_7 = block(async {
let rows = call(world, "heapq:merge", Args::default().all(&cursors, world).await?.with("key", world.closure("persistence.sqlite.authority._admission_store:latest_session_admission.<locals>.<lambda>", &[], latest_session_admission_lambda, vec![Param { name: "row", kind: "", default: None }], &[])).with("reverse", Val::Bool(true))).await?;
return Ok(Flow::Return({ let mut found_8 = None;
let mut each_10 = Each::of(world, &call(world, "builtins:map", Args::new([world.look_up("persistence.sqlite.authority._admission_store:_row").await?, rows.clone()])).await?).await?;
'search_9: while let Some(thing_11) = each_10.next(world).await? {
let row = thing_11;
if !(world.is_instance(&item(world, &row, &text("payload")).await?, &world.name("builtins:dict")?).await? && (contains(world, &item(world, &row, &text("payload")).await?, &payload_marker).await?)) { continue; }
found_8 = Some(row.clone());
break 'search_9;
}
match found_8 { Some(found_8) => found_8, None => Val::None } }));
}).await;
block(async {
let mut each_13 = Each::of(world, &cursors).await?;
while let Some(thing_14) = each_13.next(world).await? {
let cursor = thing_14;
world.call(&cursor, "close", Args::default()).await?;
}
Ok(Flow::Next)
}).await?;
match done_7? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_store:latest_session_admission.<locals>.<lambda>`
fn latest_session_admission_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(item(world, &row, &text("seq")).await?)
    })
}

/// `persistence.sqlite.authority._admission_store:claim_session_input`
fn claim_session_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let gate = locals.shared("gate");
        let head = locals.shared("head");
        let batch = locals.shared("batch");
        batch.set(
            call(
                world,
                "persistence.sqlite.authority._admission_store:check_batch",
                Args::new([
                    if world
                        .is_instance(&head.get(), &world.name("builtins:str")?)
                        .await?
                    {
                        head.get()
                    } else {
                        Val::None
                    },
                    batch.get(),
                ]),
            )
            .await?,
        );
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:claim_session_input.<locals>.write",
            &[],
            claim_session_input_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("batch", &batch),
                ("epoch", &epoch),
                ("gate", &gate),
                ("head", &head),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:claim_session_input.<locals>.write`
fn claim_session_input_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let batch = locals.shared("batch");
        let epoch = locals.shared("epoch");
        let gate = locals.shared("gate");
        let head = locals.shared("head");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:raise_gate",
            Args::new([gate.get()]),
        )
        .await?;
        let session = call(
            world,
            "persistence.sqlite.authority._admission_store:_session",
            Args::new([conn.clone(), session_id.get()]),
        )
        .await?;
        let blocked = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status FROM session_admissions WHERE target_session_id=? AND status IN ('started','unknown')"), Val::tuple([session_id.get()])])).await?, "fetchall", Args::default()).await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &blocked).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let row_2 = thing_4;
                if equal(
                    world,
                    &item(world, &row_2, &Val::Int(0)).await?,
                    &text("unknown"),
                )
                .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("unknown_execution")]),
                )
                .await?,
            )
            .await);
        }
        let worker_states = world
            .look_up("persistence.sqlite.workers._runtime_workers:worker_states")
            .await?;
        let workers = world
            .call(
                &worker_states,
                "__call__",
                Args::new([conn.clone(), session_id.get()]),
            )
            .await?;
        if contains(world, &workers, &text("unknown")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("unknown_execution")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&blocked).await? || world.is_true(&workers).await? {
            return Ok(Val::None);
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM session_admissions WHERE target_session_id=? AND status='queued' ORDER BY (intent='redirect') DESC, seq LIMIT 1"), Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?;
        if (!is_same(
            &head.get(),
            &world
                .look_up("persistence.sqlite.authority._admission_store:_ANY_HEAD")
                .await?,
        )) && (!equal(
            world,
            &if !row.is_none() {
                item(world, &row, &text("admission_id")).await?
            } else {
                Val::None
            },
            &head.get(),
        )
        .await?)
        {
            return Ok(Val::Bool(false));
        }
        if row.is_none() {
            return Ok(Val::None);
        }
        let mut siblings = list(vec![]);
        if world.is_true(&batch.get()).await? {
            siblings = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM session_admissions WHERE target_session_id=? AND status='queued' AND seq>? ORDER BY seq LIMIT ?"), Val::tuple([session_id.get(), item(world, &row, &text("seq")).await?, call(world, "builtins:len", Args::new([batch.get()])).await?])])).await?, "fetchall", Args::default()).await?;
            if !equal(
                world,
                &call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &siblings).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let sibling = thing_7;
                            all_5.push(item(world, &sibling, &text("admission_id")).await?);
                        }
                        all_5
                    })]),
                )
                .await?,
                &batch.get(),
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
        }
        if world
            .is_true(
                &op(
                    world,
                    Op::And,
                    &call(
                        world,
                        "persistence.sqlite.authority._admission_store:held_requests",
                        Args::new([conn.clone(), session_id.get()]),
                    )
                    .await?,
                    &set(world, {
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(
                            world,
                            &Val::tuple({
                                let mut all_11 = Vec::new();
                                all_11.push(row.clone());
                                all_11.extend(world.items(&siblings).await?);
                                all_11
                            }),
                        )
                        .await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let member_2 = thing_10;
                            all_8.push(item(world, &member_2, &text("request_id")).await?);
                        }
                        all_8
                    })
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
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("queue_held")]),
                )
                .await?,
            )
            .await);
        }
        let generation = op(
            world,
            Op::Add,
            &item(world, &session, &text("runtime_generation")).await?,
            &Val::Int(1),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_generation=? WHERE id=?"),
                    Val::tuple([generation.clone(), session_id.get()]),
                ]),
            )
            .await?;
        let mark = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("SELECT COALESCE(MAX(id), 0) FROM messages")]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        let started = list(vec![]);
        let mut each_12 = Each::of(
            world,
            &Val::tuple({
                let mut all_14 = Vec::new();
                all_14.push(row.clone());
                all_14.extend(world.items(&siblings).await?);
                all_14
            }),
        )
        .await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let member = thing_13;
            let changed = world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='started',owner_epoch=?,generation=?,transcript_mark=? WHERE admission_id=? AND status='queued'"), Val::tuple([epoch.get(), generation.clone(), mark.clone(), item(world, &member, &text("admission_id")).await?])])).await?;
            if !equal(world, &world.get(&changed, "rowcount").await?, &Val::Int(1)).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                        Args::new([text("stale_generation")]),
                    )
                    .await?,
                )
                .await);
            }
            let claimed = call(
                world,
                "persistence.sqlite.authority._admission_store:_row",
                Args::new([call(
                    world,
                    "persistence.sqlite.authority._admission_store:_admission",
                    Args::new([
                        conn.clone(),
                        item(world, &member, &text("admission_id")).await?,
                    ]),
                )
                .await?]),
            )
            .await?;
            put_item(
                world,
                &claimed,
                &text("queued_owner_epoch"),
                item(world, &member, &text("owner_epoch")).await?,
            )
            .await?;
            put_item(world, &claimed, &text("batch"), Val::tuple([])).await?;
            world
                .call(&started, "append", Args::new([claimed.clone()]))
                .await?;
        }
        call(
            world,
            "persistence.sqlite.authority._admission_store:_drop_wait",
            Args::new([conn.clone()])
                .all(
                    &world
                        .iterator(&list({
                            let mut all_15 = Vec::new();
                            let mut each_16 = Each::of(world, &started).await?;
                            while let Some(thing_17) = each_16.next(world).await? {
                                let member_2 = thing_17;
                                all_15.push(item(world, &member_2, &text("admission_id")).await?);
                            }
                            all_15
                        }))
                        .await?,
                    world,
                )
                .await?,
        )
        .await?;
        let new_18 = call(
            world,
            "builtins:tuple",
            Args::new([item(
                world,
                &started,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?]),
        )
        .await?;
        put_item(
            world,
            &item(world, &started, &Val::Int(0)).await?,
            &text("batch"),
            new_18,
        )
        .await?;
        item(world, &started, &Val::Int(0)).await
    })
}

/// `persistence.sqlite.authority._admission_store:hold_session_queue`
fn hold_session_queue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let request_ids = locals.shared("request_ids");
        request_ids.set(call(world, "builtins:frozenset", Args::new([request_ids.get()])).await?);
        let mut each_1 = Each::of(world, &request_ids.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            call(
                world,
                "persistence.sqlite.authority._admission_store:_text",
                Args::new([value.clone()]),
            )
            .await?;
        }
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:hold_session_queue.<locals>.write",
            &[],
            hold_session_queue_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("epoch", &epoch),
                ("request_ids", &request_ids),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:hold_session_queue.<locals>.write`
fn hold_session_queue_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let request_ids = locals.shared("request_ids");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_session",
            Args::new([conn.clone(), session_id.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:add_held",
            Args::new([conn.clone(), session_id.get(), request_ids.get()]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._admission_store:release_session_queue_hold`
fn release_session_queue_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let write = world.closure("persistence.sqlite.authority._admission_store:release_session_queue_hold.<locals>.write", &[], release_session_queue_hold_write, vec![Param { name: "conn", kind: "", default: None }], &[("epoch", &epoch), ("session_id", &session_id)]);
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:release_session_queue_hold.<locals>.write`
fn release_session_queue_hold_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:release_hold",
            Args::new([conn.clone(), session_id.get()]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._admission_store:queue_hold`
fn queue_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.authority._admission_store:held_requests",
                    Args::new([conn.clone(), session_id.clone()]),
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

/// `persistence.sqlite.authority._admission_store:return_session_claim`
fn return_session_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let generation = locals.shared("generation");
        let queued_owner_epoch = locals.shared("queued_owner_epoch");
        let batch = locals.shared("batch");
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:return_session_claim.<locals>.write",
            &[],
            return_session_claim_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("admission_id", &admission_id),
                ("batch", &batch),
                ("epoch", &epoch),
                ("generation", &generation),
                ("queued_owner_epoch", &queued_owner_epoch),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:return_session_claim.<locals>.write`
fn return_session_claim_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.shared("admission_id");
        let batch = locals.shared("batch");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        let queued_owner_epoch = locals.shared("queued_owner_epoch");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.authority._admission_store:_admission",
            Args::new([conn.clone(), admission_id.get()]),
        )
        .await?;
        if (equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("queued"),
        )
        .await?)
            && (item(world, &row, &text("generation")).await?.is_none())
        {
            return call(
                world,
                "persistence.sqlite.authority._admission_store:_row",
                Args::new([row.clone()]),
            )
            .await;
        }
        if (!equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("started"),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &row, &text("owner_epoch")).await?,
                &epoch.get(),
            )
            .await?)
            || (!is_same(
                &call(world, "builtins:type", Args::new([generation.get()])).await?,
                &world.name("builtins:int")?,
            ))
            || (!equal(
                world,
                &item(world, &row, &text("generation")).await?,
                &generation.get(),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        let session = call(
            world,
            "persistence.sqlite.authority._admission_store:_session",
            Args::new([
                conn.clone(),
                item(world, &row, &text("target_session_id")).await?,
            ]),
        )
        .await?;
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
        if (!equal(world, &item(world, &session, &text("runtime_generation")).await?, &generation.get()).await?) || world.is_true(&world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT 1 FROM worker_executions WHERE session_id IN (");
shown_1 += &shown(world, &world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([targets.clone()])).await?).await?])).await?, ' ', "").await?;
shown_1.push_str(") AND owner_epoch=? AND generation=? LIMIT 1");
Val::from(shown_1) }, Val::tuple({ let mut all_2 = Vec::new();
all_2.extend(world.items(&targets).await?);
all_2.push(epoch.get());
all_2.push(generation.get());
all_2 })])).await?, "fetchone", Args::default()).await?).await? || world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE target_session_id=? AND status='terminal' AND outcome=? AND owner_epoch=? AND generation=? LIMIT 1"), Val::tuple([item(world, &row, &text("target_session_id")).await?, world.look_up("persistence.sqlite.authority._admission_store:STEERING").await?, epoch.get(), generation.get()])])).await?, "fetchone", Args::default()).await?).await? {
return Err(raised(world, &call(world, "persistence.sqlite.authority._admission_store:AuthorityRefusal", Args::new([text("stale_generation")])).await?).await);
}
        let others = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:_execution_rows",
                    Args::new([conn.clone(), row.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let member = thing_5;
                if !(!equal(
                    world,
                    &item(world, &member, &text("admission_id")).await?,
                    &admission_id.get(),
                )
                .await?)
                {
                    continue;
                }
                all_3.push(member.clone());
            }
            all_3
        });
        if {
            let mut found_6 = false;
            let mut each_8 = Each::of(world, &others).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let member = thing_9;
                if !equal(
                    world,
                    &item(world, &member, &text("status")).await?,
                    &text("started"),
                )
                .await?
                {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.authority._admission_store:check_return_batch",
            Args::new([
                list({
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(world, &others).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let member = thing_12;
                        all_10.push(item(world, &member, &text("admission_id")).await?);
                    }
                    all_10
                }),
                batch.get(),
            ]),
        )
        .await?;
        let epochs = {
            let new_13 = NewDict::default();
            new_13
                .all(
                    &{
                        let first_14 = batch.get();
                        if world.is_true(&first_14).await? {
                            first_14
                        } else {
                            NewDict::default().done()
                        }
                    },
                    world,
                )
                .await?;
            new_13.put(admission_id.get(), queued_owner_epoch.get());
            new_13.done()
        };
        let mut each_15 = Each::of(
            world,
            &Val::tuple({
                let mut all_17 = Vec::new();
                all_17.push(admission_id.get());
                all_17.extend(
                    world
                        .items(
                            &world
                                .iterator(&list({
                                    let mut all_18 = Vec::new();
                                    let mut each_19 = Each::of(world, &others).await?;
                                    while let Some(thing_20) = each_19.next(world).await? {
                                        let member = thing_20;
                                        all_18.push(
                                            item(world, &member, &text("admission_id")).await?,
                                        );
                                    }
                                    all_18
                                }))
                                .await?,
                        )
                        .await?,
                );
                all_17
            }),
        )
        .await?;
        while let Some(thing_16) = each_15.next(world).await? {
            let member_id = thing_16;
            let member_epoch = item(world, &epochs, &member_id).await?;
            world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='queued',owner_epoch=?,generation=NULL,transcript_mark=NULL WHERE admission_id=? AND status='started'"), Val::tuple([member_epoch.clone(), member_id.clone()])])).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_generation=? WHERE id=?"),
                    Val::tuple([
                        op(world, Op::Sub, &generation.get(), &Val::Int(1)).await?,
                        item(world, &row, &text("target_session_id")).await?,
                    ]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_drop_wait",
            Args::new([conn.clone(), admission_id.get()])
                .all(
                    &world
                        .iterator(&list({
                            let mut all_21 = Vec::new();
                            let mut each_22 = Each::of(world, &others).await?;
                            while let Some(thing_23) = each_22.next(world).await? {
                                let member = thing_23;
                                all_21.push(item(world, &member, &text("admission_id")).await?);
                            }
                            all_21
                        }))
                        .await?,
                    world,
                )
                .await?,
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_row",
            Args::new([call(
                world,
                "persistence.sqlite.authority._admission_store:_admission",
                Args::new([conn.clone(), admission_id.get()]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._admission_store:settle_session_input`
fn settle_session_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let generation = locals.shared("generation");
        let outcome = locals.shared("outcome");
        let result = locals.shared("result");
        let transfers = locals.shared("_transfers");
        let boundary = locals.shared("boundary");
        if !contains(
            world,
            &Val::tuple([
                text("completed"),
                text("interrupted"),
                text("rejected"),
                text("failed"),
            ]),
            &outcome.get(),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:settle_session_input.<locals>.write",
            &[],
            settle_session_input_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("_transfers", &transfers),
                ("admission_id", &admission_id),
                ("boundary", &boundary),
                ("epoch", &epoch),
                ("generation", &generation),
                ("holder", &holder),
                ("outcome", &outcome),
                ("result", &result),
            ],
        );
        world
            .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:settle_session_input.<locals>.write`
fn settle_session_input_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let transfers = locals.shared("_transfers");
        let admission_id = locals.shared("admission_id");
        let boundary = locals.shared("boundary");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        let holder = locals.shared("holder");
        let outcome = locals.shared("outcome");
        let result = locals.shared("result");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.authority._admission_store:_current_claim",
            Args::new([
                conn.clone(),
                epoch.get(),
                admission_id.get(),
                generation.get(),
            ]),
        )
        .await?;
        let members = call(
            world,
            "persistence.sqlite.authority._admission_store:_execution_rows",
            Args::new([conn.clone(), row.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_retire_admission_workers",
            Args::new([conn.clone(), row.clone(), epoch.get()]),
        )
        .await?;
        if !boundary.get().is_none() {
            call(
                world,
                "persistence.sqlite.authority._admission_store:close_discarded_turn",
                Args::new([
                    holder.get(),
                    conn.clone(),
                    row.clone(),
                    world.get(&boundary.get(), "notice").await?,
                ])
                .with(
                    "replace_after",
                    world.get(&boundary.get(), "replace_after").await?,
                )
                .with(
                    "display_metadata",
                    world.get(&boundary.get(), "display_metadata").await?,
                ),
            )
            .await?;
        }
        let mut each_1 = Each::of(world, &members).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let member = thing_2;
            if !result.get().is_none() {
                call(
                    world,
                    "persistence.sqlite.authority._admission_store:_store_result",
                    Args::new([conn.clone(), member.clone(), result.get()]),
                )
                .await?;
            }
            world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='terminal',outcome=? WHERE admission_id=?"), Val::tuple([outcome.get(), item(world, &member, &text("admission_id")).await?])])).await?;
        }
        call(
            world,
            "persistence.sqlite.authority._admission_store:_drop_wait",
            Args::new([conn.clone()])
                .all(
                    &world
                        .iterator(&list({
                            let mut all_3 = Vec::new();
                            let mut each_4 = Each::of(world, &members).await?;
                            while let Some(thing_5) = each_4.next(world).await? {
                                let member_2 = thing_5;
                                all_3.push(item(world, &member_2, &text("admission_id")).await?);
                            }
                            all_3
                        }))
                        .await?,
                    world,
                )
                .await?,
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:settle_steer_transfers",
            Args::new([conn.clone()])
                .with("epoch", epoch.get())
                .with("generation", generation.get())
                .with("transfers", transfers.get())
                .with("outcome", outcome.get()),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                    Val::tuple([item(world, &row, &text("target_session_id")).await?]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_row",
            Args::new([call(
                world,
                "persistence.sqlite.authority._admission_store:_admission",
                Args::new([conn.clone(), admission_id.get()]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._admission_store:_store_result`
fn store_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        let result = locals.take("result");
        let result_prefix = world
            .look_up("persistence.sqlite.authority._runtime:RESULT_PREFIX")
            .await?;
        let encoded = call(
            world,
            "persistence.sqlite.authority._admission_store:_json",
            Args::new([call(
                world,
                "persistence.sqlite.authority._admission_store:encode_result",
                Args::new([call(
                    world,
                    "persistence.sqlite.authority._admission_store:compact_result",
                    Args::new([result.clone()]).with(
                        "user_message",
                        world
                            .call(
                                &call(
                                    world,
                                    "json:loads",
                                    Args::new([item(world, &row, &text("payload_json")).await?]),
                                )
                                .await?,
                                "get",
                                Args::new([text("text")]),
                            )
                            .await?,
                    ),
                )
                .await?]),
            )
            .await?]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value"), Val::tuple([op(world, Op::Add, &result_prefix, &item(world, &row, &text("admission_id")).await?).await?, call(world, "persistence.sqlite.authority._admission_store:_sqlite_text", Args::new([encoded.clone()])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_store:_current_claim`
fn current_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let row = call(
            world,
            "persistence.sqlite.authority._admission_store:_admission",
            Args::new([conn.clone(), admission_id.clone()]),
        )
        .await?;
        let session = call(
            world,
            "persistence.sqlite.authority._admission_store:_session",
            Args::new([
                conn.clone(),
                item(world, &row, &text("target_session_id")).await?,
            ]),
        )
        .await?;
        if (!equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("started"),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &row, &text("owner_epoch")).await?,
                &epoch,
            )
            .await?)
            || (!is_same(
                &call(world, "builtins:type", Args::new([generation.clone()])).await?,
                &world.name("builtins:int")?,
            ))
            || (!equal(
                world,
                &item(world, &row, &text("generation")).await?,
                &generation,
            )
            .await?)
            || (!equal(
                world,
                &item(world, &session, &text("runtime_generation")).await?,
                &generation,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.authority._admission_store:_held_wait`
fn held_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let row = call(
            world,
            "persistence.sqlite.authority._admission_store:_meta_row",
            Args::new([
                conn.clone(),
                op(
                    world,
                    Op::Add,
                    &world
                        .look_up("persistence.sqlite.authority._admission_store:WAIT_PREFIX")
                        .await?,
                    &admission_id,
                )
                .await?,
            ]),
        )
        .await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            call(
                world,
                "json:loads",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.authority._admission_store:_drop_wait`
fn drop_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_ids = locals.take("admission_ids");
        call(world, "persistence.sqlite.authority._admission_store:_delete_meta", Args::new([conn.clone()]).all(&world.iterator(&list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &admission_ids).await?;
while let Some(thing_3) = each_2.next(world).await? {
let admission_id = thing_3;
all_1.push(op(world, Op::Add, &world.look_up("persistence.sqlite.authority._admission_store:WAIT_PREFIX").await?, &admission_id).await?);
}
all_1 })).await?, world).await?).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_store:record_session_wait`
fn record_session_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let generation = locals.shared("generation");
        let first_observed_at = locals.take("first_observed_at");
        let deadline_at = locals.take("deadline_at");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.authority._admission_store:wait_values",
                Args::new([first_observed_at.clone(), deadline_at.clone()]),
            )
            .await?,
        )
        .await?;
        let first = Shared::of(part_1);
        let deadline = Shared::of(part_2);
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:record_session_wait.<locals>.write",
            &[],
            record_session_wait_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("admission_id", &admission_id),
                ("deadline", &deadline),
                ("epoch", &epoch),
                ("first", &first),
                ("generation", &generation),
            ],
        );
        world
            .call(
                &holder,
                "_execute_write",
                Args::new([write.clone()]).with(
                    "patience_s",
                    world.get(&holder, "_ACTIVITY_WRITE_PATIENCE_S").await?,
                ),
            )
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:record_session_wait.<locals>.write`
fn record_session_wait_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.shared("admission_id");
        let deadline = locals.shared("deadline");
        let epoch = locals.shared("epoch");
        let first = locals.shared("first");
        let generation = locals.shared("generation");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.authority._admission_store:_current_claim",
            Args::new([
                conn.clone(),
                epoch.get(),
                admission_id.get(),
                generation.get(),
            ]),
        )
        .await?;
        let record = call(
            world,
            "persistence.sqlite.authority._admission_store:merged_wait",
            Args::new([call(
                world,
                "persistence.sqlite.authority._admission_store:_held_wait",
                Args::new([conn.clone(), admission_id.get()]),
            )
            .await?])
            .with("epoch", epoch.get())
            .with("generation", generation.get())
            .with("first", first.get())
            .with("deadline", deadline.get()),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._admission_store:WAIT_PREFIX").await?, &admission_id.get()).await?, call(world, "persistence.sqlite.authority._admission_store:_json", Args::new([record.clone()])).await?])])).await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:wait_view",
            Args::new([
                admission_id.get(),
                record.clone(),
                item(world, &row, &text("status")).await?,
                item(world, &row, &text("owner_epoch")).await?,
                item(world, &row, &text("generation")).await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._admission_store:clear_session_wait`
fn clear_session_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let generation = locals.shared("generation");
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:clear_session_wait.<locals>.write",
            &[],
            clear_session_wait_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("admission_id", &admission_id),
                ("epoch", &epoch),
                ("generation", &generation),
            ],
        );
        world
            .call(
                &holder,
                "_execute_write",
                Args::new([write.clone()]).with(
                    "patience_s",
                    world.get(&holder, "_ACTIVITY_WRITE_PATIENCE_S").await?,
                ),
            )
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:clear_session_wait.<locals>.write`
fn clear_session_wait_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.shared("admission_id");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let held = call(
            world,
            "persistence.sqlite.authority._admission_store:_held_wait",
            Args::new([conn.clone(), admission_id.get()]),
        )
        .await?;
        if held.is_none()
            || (!equal(
                world,
                &world.call(&held, "get", Args::new([text("epoch")])).await?,
                &epoch.get(),
            )
            .await?)
            || (!equal(
                world,
                &world
                    .call(&held, "get", Args::new([text("generation")]))
                    .await?,
                &generation.get(),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "persistence.sqlite.authority._admission_store:_drop_wait",
            Args::new([conn.clone(), admission_id.get()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.authority._admission_store:read_session_wait`
fn read_session_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let admission_id = locals.take("admission_id");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let held = call(world, "persistence.sqlite.authority._admission_store:_held_wait", Args::new([conn.clone(), admission_id.clone()])).await?;
if held.is_none() {
return Ok(Flow::Return(Val::None));
}
let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, owner_epoch, generation FROM session_admissions WHERE admission_id=?"), Val::tuple([admission_id.clone()])])).await?, "fetchone", Args::default()).await?;
return Ok(Flow::Return(if row.is_none() { Val::None } else { call(world, "persistence.sqlite.authority._admission_store:wait_view", Args::new([admission_id.clone(), held.clone(), item(world, &row, &Val::Int(0)).await?, item(world, &row, &Val::Int(1)).await?, item(world, &row, &Val::Int(2)).await?])).await? }));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_store:cancel_session_input`
fn cancel_session_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:cancel_session_input.<locals>.write",
            &[],
            cancel_session_input_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("admission_id", &admission_id), ("epoch", &epoch)],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:cancel_session_input.<locals>.write`
fn cancel_session_input_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.shared("admission_id");
        let epoch = locals.shared("epoch");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.authority._admission_store:_admission",
            Args::new([conn.clone(), admission_id.get()]),
        )
        .await?;
        if equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("unknown"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("unknown_execution")]),
                )
                .await?,
            )
            .await);
        }
        if (equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("started"),
        )
        .await?)
            || (equal(
                world,
                &item(world, &row, &text("outcome")).await?,
                &world
                    .look_up("persistence.sqlite.authority._admission_store:STEERING")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        if equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("queued"),
        )
        .await?
        {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        world
                            .look_up("persistence.sqlite.authority._admission_store:_CANCEL_QUEUED")
                            .await?,
                        Val::tuple([admission_id.get()]),
                    ]),
                )
                .await?;
        }
        call(
            world,
            "persistence.sqlite.authority._admission_store:_row",
            Args::new([call(
                world,
                "persistence.sqlite.authority._admission_store:_admission",
                Args::new([conn.clone(), admission_id.get()]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority._admission_store:steer_replayed`
fn steer_replayed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(Val::Bool(
            (equal(
                world,
                &item(world, &row, &text("status")).await?,
                &text("terminal"),
            )
            .await?)
                && (contains(
                    world,
                    &Val::tuple([
                        world
                            .look_up("persistence.sqlite.authority._admission_store:STEERING")
                            .await?,
                        text("steered"),
                    ]),
                    &item(world, &row, &text("outcome")).await?,
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite.authority._admission_store:steer_session_input`
fn steer_session_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let generation = locals.shared("generation");
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:steer_session_input.<locals>.write",
            &[],
            steer_session_input_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("admission_id", &admission_id),
                ("epoch", &epoch),
                ("generation", &generation),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:steer_session_input.<locals>.write`
fn steer_session_input_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.shared("admission_id");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.authority._admission_store:_admission",
            Args::new([conn.clone(), admission_id.get()]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:steer_replayed",
                    Args::new([row.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::tuple([
                call(
                    world,
                    "persistence.sqlite.authority._admission_store:_row",
                    Args::new([row.clone()]),
                )
                .await?,
                Val::Bool(false),
            ]));
        }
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
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("admission_started")]),
                )
                .await?,
            )
            .await);
        }
        if (!is_same(&call(world, "builtins:type", Args::new([generation.get()])).await?, &world.name("builtins:int")?)) || (world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE target_session_id=? AND status='started' AND owner_epoch=? AND generation=?"), Val::tuple([item(world, &row, &text("target_session_id")).await?, epoch.get(), generation.get()])])).await?, "fetchone", Args::default()).await?.is_none()) {
return Err(raised(world, &call(world, "persistence.sqlite.authority._admission_store:AuthorityRefusal", Args::new([text("session_idle")])).await?).await);
}
        world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='terminal',outcome=?,owner_epoch=?,generation=? WHERE admission_id=?"), Val::tuple([world.look_up("persistence.sqlite.authority._admission_store:STEERING").await?, epoch.get(), generation.get(), admission_id.get()])])).await?;
        Ok(Val::tuple([
            call(
                world,
                "persistence.sqlite.authority._admission_store:_row",
                Args::new([call(
                    world,
                    "persistence.sqlite.authority._admission_store:_admission",
                    Args::new([conn.clone(), admission_id.get()]),
                )
                .await?]),
            )
            .await?,
            Val::Bool(true),
        ]))
    })
}

/// `persistence.sqlite.authority._admission_store:revert_steer_input`
fn revert_steer_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let generation = locals.shared("generation");
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:revert_steer_input.<locals>.write",
            &[],
            revert_steer_input_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("admission_id", &admission_id),
                ("epoch", &epoch),
                ("generation", &generation),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:revert_steer_input.<locals>.write`
fn revert_steer_input_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.shared("admission_id");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_requeue_transfer",
            Args::new([conn.clone()])
                .with("admission_id", admission_id.get())
                .with("epoch", epoch.get())
                .with("generation", generation.get()),
        )
        .await
    })
}

/// `persistence.sqlite.authority._admission_store:rehome_queued_inputs`
fn rehome_queued_inputs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let old_session_id = locals.shared("old_session_id");
        let new_session_id = locals.shared("new_session_id");
        let principal_prefix = locals.shared("principal_prefix");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                old_session_id.get(),
                new_session_id.get(),
                principal_prefix.get(),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            call(
                world,
                "persistence.sqlite.authority._admission_store:_text",
                Args::new([value.clone()]),
            )
            .await?;
        }
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:rehome_queued_inputs.<locals>.write",
            &[],
            rehome_queued_inputs_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("epoch", &epoch),
                ("new_session_id", &new_session_id),
                ("old_session_id", &old_session_id),
                ("principal_prefix", &principal_prefix),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:rehome_queued_inputs.<locals>.write`
fn rehome_queued_inputs_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let new_session_id = locals.shared("new_session_id");
        let old_session_id = locals.shared("old_session_id");
        let principal_prefix = locals.shared("principal_prefix");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_session",
            Args::new([conn.clone(), new_session_id.get()]),
        )
        .await?;
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE target_session_id=? AND status='unknown'"), Val::tuple([old_session_id.get()])])).await?, "fetchone", Args::default()).await?).await? {
return Ok(list(vec![]));
}
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM session_admissions WHERE target_session_id=? AND status='queued' AND substr(principal_id,1,?)=? ORDER BY seq"), Val::tuple([old_session_id.get(), call(world, "builtins:len", Args::new([principal_prefix.get()])).await?, principal_prefix.get()])])).await?, "fetchall", Args::default()).await?;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let digest = call(
                world,
                "persistence.sqlite.authority._admission_store:admission_fingerprint",
                Args::default()
                    .with("canonical_target", new_session_id.get())
                    .with("payload", {
                        let new_3 = NewDict::default();
                        new_3.put(
                            text("input"),
                            call(
                                world,
                                "persistence.sqlite.authority._admission_store:retry_input",
                                Args::new([call(
                                    world,
                                    "json:loads",
                                    Args::new([item(world, &row, &text("payload_json")).await?]),
                                )
                                .await?]),
                            )
                            .await?,
                        );
                        new_3.put(text("intent"), item(world, &row, &text("intent")).await?);
                        new_3.done()
                    }),
            )
            .await?;
            world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET target_session_id=?,lineage_json=?,payload_digest=? WHERE admission_id=? AND status='queued'"), Val::tuple([new_session_id.get(), call(world, "json:dumps", Args::new([list(vec![new_session_id.get()])])).await?, digest.clone(), item(world, &row, &text("admission_id")).await?])])).await?;
        }
        if world.is_true(&rows).await? {
            call(
                world,
                "persistence.sqlite.authority._admission_store:add_held",
                Args::new([
                    conn.clone(),
                    new_session_id.get(),
                    op(
                        world,
                        Op::And,
                        &call(
                            world,
                            "persistence.sqlite.authority._admission_store:held_requests",
                            Args::new([conn.clone(), old_session_id.get()]),
                        )
                        .await?,
                        &set(world, {
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(world, &rows).await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let row_2 = thing_6;
                                all_4.push(item(world, &row_2, &text("request_id")).await?);
                            }
                            all_4
                        })
                        .await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            let mut each_7 = Each::of(
                world,
                &Val::tuple([old_session_id.get(), new_session_id.get()]),
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let sid = thing_8;
                world.call(&conn, "execute", Args::new([text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"), Val::tuple([sid.clone()])])).await?;
            }
        }
        Ok(list({
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(world, &rows).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let row_2 = thing_11;
                all_9.push(item(world, &row_2, &text("admission_id")).await?);
            }
            all_9
        }))
    })
}

/// `persistence.sqlite.authority._admission_store:retarget_local_automation`
fn retarget_local_automation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let session_id = locals.shared("session_id");
        let principal_id = locals.shared("principal_id");
        let old_targets = locals.shared("old_targets");
        let new_target = locals.shared("new_target");
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.push(session_id.get());
                all_3.push(principal_id.get());
                all_3.push(new_target.get());
                all_3.extend(world.items(&old_targets.get()).await?);
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            call(
                world,
                "persistence.sqlite.authority._admission_store:_text",
                Args::new([value.clone()]),
            )
            .await?;
        }
        old_targets.set(call(world, "builtins:set", Args::new([old_targets.get()])).await?);
        let write = world.closure("persistence.sqlite.authority._admission_store:retarget_local_automation.<locals>.write", &[], retarget_local_automation_write, vec![Param { name: "conn", kind: "", default: None }], &[("epoch", &epoch), ("new_target", &new_target), ("old_targets", &old_targets), ("principal_id", &principal_id), ("session_id", &session_id)]);
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:retarget_local_automation.<locals>.write`
fn retarget_local_automation_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let new_target = locals.shared("new_target");
        let old_targets = locals.shared("old_targets");
        let principal_id = locals.shared("principal_id");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_session",
            Args::new([conn.clone(), new_target.get()]),
        )
        .await?;
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE target_session_id=? AND status='unknown'"), Val::tuple([session_id.get()])])).await?, "fetchone", Args::default()).await?).await? {
return Ok(list(vec![]));
}
        let moved = list(vec![]);
        let mut each_1 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM session_admissions WHERE target_session_id=? AND status='queued' AND principal_id=? ORDER BY seq"), Val::tuple([session_id.get(), principal_id.get()])])).await?, "fetchall", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let payload = call(
                world,
                "json:loads",
                Args::new([item(world, &row, &text("payload_json")).await?]),
            )
            .await?;
            let descriptor = if world
                .is_instance(&payload, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&payload, "get", Args::new([text("local_automation_v1")]))
                    .await?
            } else {
                Val::None
            };
            if !(world
                .is_instance(&descriptor, &world.name("builtins:dict")?)
                .await?)
                || (!contains(
                    world,
                    &old_targets.get(),
                    &world
                        .call(&descriptor, "get", Args::new([text("target")]))
                        .await?,
                )
                .await?)
            {
                continue;
            }
            put_item(world, &descriptor, &text("target"), new_target.get()).await?;
            let stored_payload = call(
                world,
                "persistence.sqlite.authority._admission_store:_sqlite_payload_json",
                Args::new([payload.clone()]),
            )
            .await?;
            let digest = call(
                world,
                "persistence.sqlite.authority._admission_store:admission_fingerprint",
                Args::default()
                    .with("canonical_target", session_id.get())
                    .with("payload", {
                        let new_3 = NewDict::default();
                        new_3.put(
                            text("input"),
                            call(
                                world,
                                "persistence.sqlite.authority._admission_store:retry_input",
                                Args::new([call(
                                    world,
                                    "json:loads",
                                    Args::new([stored_payload.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        );
                        new_3.put(text("intent"), item(world, &row, &text("intent")).await?);
                        new_3.done()
                    }),
            )
            .await?;
            world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET payload_json=?,payload_digest=? WHERE admission_id=? AND status='queued'"), Val::tuple([stored_payload.clone(), digest.clone(), item(world, &row, &text("admission_id")).await?])])).await?;
            world
                .call(
                    &moved,
                    "append",
                    Args::new([item(world, &row, &text("admission_id")).await?]),
                )
                .await?;
        }
        if world.is_true(&moved).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                        Val::tuple([session_id.get()]),
                    ]),
                )
                .await?;
        }
        Ok(moved.clone())
    })
}

/// `persistence.sqlite.authority._admission_store:recover_session_inputs`
fn recover_session_inputs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let write = world.closure(
            "persistence.sqlite.authority._admission_store:recover_session_inputs.<locals>.write",
            &[],
            recover_session_inputs_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("epoch", &epoch)],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:recover_session_inputs.<locals>.write`
fn recover_session_inputs_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let retire_stale_children = world
            .look_up("persistence.sqlite.workers._runtime_workers:retire_stale_children")
            .await?;
        let transfer_detached_workers = world
            .look_up("persistence.sqlite.workers._runtime_workers:transfer_detached_workers")
            .await?;
        world
            .call(
                &transfer_detached_workers,
                "__call__",
                Args::new([conn.clone(), epoch.get()]),
            )
            .await?;
        world
            .call(
                &retire_stale_children,
                "__call__",
                Args::new([conn.clone(), epoch.get()]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE worker_executions SET status='unknown' WHERE status IN ('registered','running') AND owner_epoch!=?"), Val::tuple([epoch.get()])])).await?;
        world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET outcome='interrupted' WHERE status='terminal' AND outcome=? AND owner_epoch!=?"), Val::tuple([world.look_up("persistence.sqlite.authority._admission_store:STEERING").await?, epoch.get()])])).await?;
        world.get(&world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='unknown' WHERE status='started' AND owner_epoch!=?"), Val::tuple([epoch.get()])])).await?, "rowcount").await
    })
}

/// `persistence.sqlite.authority._admission_store:_canonical_chain`
fn canonical_chain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let chain_step_sql = world
            .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_STEP_SQL")
            .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_session",
            Args::new([conn.clone(), session_id.clone()]),
        )
        .await?;
        let chain = list(vec![session_id.clone()]);
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(100)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let child = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                chain_step_sql.clone(),
                                Val::tuple([item(world, &chain, &Val::Int(-1)).await?]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if child.is_none() {
                return Ok(chain.clone());
            }
            if contains(world, &chain, &item(world, &child, &text("id")).await?).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &chain,
                    "append",
                    Args::new([item(world, &child, &text("id")).await?]),
                )
                .await?;
        }
        return Err(raised(
            world,
            &call(
                world,
                "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                Args::new([text("admission_conflict")]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.authority._admission_store:resolve_unknown_session_input`
fn resolve_unknown_session_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let admission_id = locals.shared("admission_id");
        let generation = locals.shared("generation");
        let notice = locals.shared("notice");
        let captured = locals.shared("_captured");
        let owner_settle = locals.shared("owner_settle");
        let result_prefix = Shared::of(
            world
                .look_up("persistence.sqlite.authority._runtime:RESULT_PREFIX")
                .await?,
        );
        let write = world.closure("persistence.sqlite.authority._admission_store:resolve_unknown_session_input.<locals>.write", &[], resolve_unknown_session_input_write, vec![Param { name: "conn", kind: "", default: None }], &[("RESULT_PREFIX", &result_prefix), ("_captured", &captured), ("admission_id", &admission_id), ("epoch", &epoch), ("generation", &generation), ("holder", &holder), ("notice", &notice), ("owner_settle", &owner_settle)]);
        world
            .call(&holder.get(), "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_store:resolve_unknown_session_input.<locals>.write`
fn resolve_unknown_session_input_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let result_prefix = locals.shared("RESULT_PREFIX");
        let captured = locals.shared("_captured");
        let admission_id = locals.shared("admission_id");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        let holder = locals.shared("holder");
        let notice = locals.shared("notice");
        let owner_settle = locals.shared("owner_settle");
        call(
            world,
            "persistence.sqlite.authority._admission_store:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.authority._admission_store:_admission",
            Args::new([conn.clone(), admission_id.get()]),
        )
        .await?;
        if !world.is_true(&owner_settle.get()).await?
            && (is_same(
                &call(world, "builtins:type", Args::new([generation.get()])).await?,
                &world.name("builtins:int")?,
            ))
            && (equal(
                world,
                &item(world, &row, &text("generation")).await?,
                &generation.get(),
            )
            .await?)
            && (equal(
                world,
                &item(world, &row, &text("status")).await?,
                &text("terminal"),
            )
            .await?)
            && ((equal(
                world,
                &item(world, &row, &text("outcome")).await?,
                &text("interrupted"),
            )
            .await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([
                                            text("SELECT 1 FROM state_meta WHERE key=?"),
                                            Val::tuple([op(
                                                world,
                                                Op::Add,
                                                &result_prefix.get(),
                                                &admission_id.get(),
                                            )
                                            .await?]),
                                        ]),
                                    )
                                    .await?,
                                "fetchone",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
        {
            return call(
                world,
                "persistence.sqlite.authority._admission_store:_row",
                Args::new([row.clone()]),
            )
            .await;
        }
        if (!is_same(
            &call(world, "builtins:type", Args::new([generation.get()])).await?,
            &world.name("builtins:int")?,
        )) || (!equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("unknown"),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &row, &text("generation")).await?,
                &generation.get(),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        let detached_hold_for_admission = world
            .look_up("persistence.sqlite.workers._runtime_workers:detached_hold_for_admission")
            .await?;
        let members = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:_execution_rows",
                    Args::new([conn.clone(), row.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let member_2 = thing_3;
                if !(equal(
                    world,
                    &item(world, &member_2, &text("status")).await?,
                    &text("unknown"),
                )
                .await?)
                {
                    continue;
                }
                all_1.push(member_2.clone());
            }
            all_1
        });
        if {
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &members).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let member_2 = thing_7;
                if !world
                    .call(
                        &detached_hold_for_admission,
                        "__call__",
                        Args::new([
                            conn.clone(),
                            item(world, &member_2, &text("admission_id")).await?,
                        ]),
                    )
                    .await?
                    .is_none()
                {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                    Args::new([text("unknown_execution")])
                        .with("detail", text("detached_worker_unverified")),
                )
                .await?,
            )
            .await);
        }
        let mut outcome = text("interrupted");
        let mut member = Val::None;
        if !captured.get().is_none()
            && (equal(
                world,
                &item(world, &row, &text("owner_epoch")).await?,
                &epoch.get(),
            )
            .await?)
        {
            let [part_8, part_9] = unpack(world, &captured.get()).await?;
            outcome = part_8;
            let stored = part_9;
            if !contains(
                world,
                &Val::tuple([text("completed"), text("interrupted"), text("failed")]),
                &outcome,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._admission_store:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            let mut each_10 = Each::of(world, &members).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                member = thing_11;
                call(
                    world,
                    "persistence.sqlite.authority._admission_store:_store_result",
                    Args::new([conn.clone(), member.clone(), stored.clone()]),
                )
                .await?;
            }
        }
        call(
            world,
            "persistence.sqlite.authority._admission_store:close_discarded_turn",
            Args::new([
                holder.get(),
                conn.clone(),
                row.clone(),
                if !captured.get().is_none()
                    && (equal(
                        world,
                        &item(world, &row, &text("owner_epoch")).await?,
                        &epoch.get(),
                    )
                    .await?)
                {
                    Val::None
                } else {
                    notice.get()
                },
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_retire_admission_workers",
            Args::new([
                conn.clone(),
                row.clone(),
                item(world, &row, &text("owner_epoch")).await?,
            ]),
        )
        .await?;
        let mut each_12 = Each::of(world, &members).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            member = thing_13;
            world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='terminal',outcome=? WHERE admission_id=?"), Val::tuple([outcome.clone(), item(world, &member, &text("admission_id")).await?])])).await?;
        }
        call(
            world,
            "persistence.sqlite.authority._admission_store:_drop_wait",
            Args::new([conn.clone()])
                .all(
                    &world
                        .iterator(&list({
                            let mut all_14 = Vec::new();
                            let mut each_15 = Each::of(world, &members).await?;
                            while let Some(thing_16) = each_15.next(world).await? {
                                let member_2 = thing_16;
                                all_14.push(item(world, &member_2, &text("admission_id")).await?);
                            }
                            all_14
                        }))
                        .await?,
                    world,
                )
                .await?,
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                    Val::tuple([item(world, &row, &text("target_session_id")).await?]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.authority._admission_store:_row",
            Args::new([call(
                world,
                "persistence.sqlite.authority._admission_store:_admission",
                Args::new([conn.clone(), admission_id.get()]),
            )
            .await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._admission_store:admit_session_input",
        admit_session_input
    ),
    code!(
        "persistence.sqlite.authority._admission_store:admit_session_input.<locals>.write",
        admit_session_input_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:get_session_admission",
        get_session_admission
    ),
    code!(
        "persistence.sqlite.authority._admission_store:find_session_admission",
        find_session_admission
    ),
    code!(
        "persistence.sqlite.authority._admission_store:list_session_admissions",
        list_session_admissions
    ),
    code!(
        "persistence.sqlite.authority._admission_store:latest_session_admission",
        latest_session_admission
    ),
    code!(
        "persistence.sqlite.authority._admission_store:latest_session_admission.<locals>.<lambda>",
        latest_session_admission_lambda
    ),
    code!(
        "persistence.sqlite.authority._admission_store:claim_session_input",
        claim_session_input
    ),
    code!(
        "persistence.sqlite.authority._admission_store:claim_session_input.<locals>.write",
        claim_session_input_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:hold_session_queue",
        hold_session_queue
    ),
    code!(
        "persistence.sqlite.authority._admission_store:hold_session_queue.<locals>.write",
        hold_session_queue_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:release_session_queue_hold",
        release_session_queue_hold
    ),
    code!(
        "persistence.sqlite.authority._admission_store:release_session_queue_hold.<locals>.write",
        release_session_queue_hold_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:queue_hold",
        queue_hold
    ),
    code!(
        "persistence.sqlite.authority._admission_store:return_session_claim",
        return_session_claim
    ),
    code!(
        "persistence.sqlite.authority._admission_store:return_session_claim.<locals>.write",
        return_session_claim_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:settle_session_input",
        settle_session_input
    ),
    code!(
        "persistence.sqlite.authority._admission_store:settle_session_input.<locals>.write",
        settle_session_input_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:_store_result",
        store_result
    ),
    code!(
        "persistence.sqlite.authority._admission_store:_current_claim",
        current_claim
    ),
    code!(
        "persistence.sqlite.authority._admission_store:_held_wait",
        held_wait
    ),
    code!(
        "persistence.sqlite.authority._admission_store:_drop_wait",
        drop_wait
    ),
    code!(
        "persistence.sqlite.authority._admission_store:record_session_wait",
        record_session_wait
    ),
    code!(
        "persistence.sqlite.authority._admission_store:record_session_wait.<locals>.write",
        record_session_wait_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:clear_session_wait",
        clear_session_wait
    ),
    code!(
        "persistence.sqlite.authority._admission_store:clear_session_wait.<locals>.write",
        clear_session_wait_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:read_session_wait",
        read_session_wait
    ),
    code!(
        "persistence.sqlite.authority._admission_store:cancel_session_input",
        cancel_session_input
    ),
    code!(
        "persistence.sqlite.authority._admission_store:cancel_session_input.<locals>.write",
        cancel_session_input_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:steer_replayed",
        steer_replayed
    ),
    code!(
        "persistence.sqlite.authority._admission_store:steer_session_input",
        steer_session_input
    ),
    code!(
        "persistence.sqlite.authority._admission_store:steer_session_input.<locals>.write",
        steer_session_input_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:revert_steer_input",
        revert_steer_input
    ),
    code!(
        "persistence.sqlite.authority._admission_store:revert_steer_input.<locals>.write",
        revert_steer_input_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:rehome_queued_inputs",
        rehome_queued_inputs
    ),
    code!(
        "persistence.sqlite.authority._admission_store:rehome_queued_inputs.<locals>.write",
        rehome_queued_inputs_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:retarget_local_automation",
        retarget_local_automation
    ),
    code!(
        "persistence.sqlite.authority._admission_store:retarget_local_automation.<locals>.write",
        retarget_local_automation_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:recover_session_inputs",
        recover_session_inputs
    ),
    code!(
        "persistence.sqlite.authority._admission_store:recover_session_inputs.<locals>.write",
        recover_session_inputs_write
    ),
    code!(
        "persistence.sqlite.authority._admission_store:_canonical_chain",
        canonical_chain
    ),
    code!(
        "persistence.sqlite.authority._admission_store:resolve_unknown_session_input",
        resolve_unknown_session_input
    ),
    code!(
        "persistence.sqlite.authority._admission_store:resolve_unknown_session_input.<locals>.write",
        resolve_unknown_session_input_write
    ),
];
