//! `persistence.sqlite.authority._runtime_guards` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._runtime_guards:_ended_by_compression`
fn ended_by_compression(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(Val::Bool(
            !row.is_none()
                && (!item(world, &row, &text("ended_at")).await?.is_none())
                && (equal(
                    world,
                    &item(world, &row, &text("end_reason")).await?,
                    &text("compression"),
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite.authority._runtime_guards:require_not_executing`
fn require_not_executing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sid = thing_2;
            let admissions = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status FROM session_admissions WHERE target_session_id=? AND status IN ('started','unknown')"), Val::tuple([sid.clone()])])).await?, "fetchall", Args::default()).await?;
            let workers = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status FROM worker_executions WHERE session_id=? AND status IN ('registered','running','unknown')"), Val::tuple([sid.clone()])])).await?, "fetchall", Args::default()).await?;
            let states = set(world, {
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &list({
                        let mut all_6 = Vec::new();
                        all_6.extend(world.items(&admissions).await?);
                        all_6.extend(world.items(&workers).await?);
                        all_6
                    }),
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(item(world, &row, &Val::Int(0)).await?);
                }
                all_3
            })
            .await?;
            if contains(world, &states, &text("unknown")).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._runtime_guards:AuthorityRefusal",
                        Args::new([text("unknown_execution")]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&states).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._runtime_guards:AuthorityRefusal",
                        Args::new([text("session_busy")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_guards:_require_transcript_unleased`
fn require_transcript_unleased(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        if world.is_true(&call(world, "persistence.sqlite.authority._runtime_guards:_ended_by_compression", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.authority._runtime_guards:_ENDED_ROW_SQL").await?, Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?])).await?).await? {
return Ok(Val::None);
}
        let check_transcript_write_guards = world
            .look_up(
                "persistence.sqlite.conversation._store.messages:_check_transcript_write_guards",
            )
            .await?;
        world
            .call(
                &check_transcript_write_guards,
                "__call__",
                Args::new([holder.clone(), conn.clone(), sid.clone(), Val::None])
                    .with("reject_active_turn_lease", Val::Bool(true))
                    .with("reject_active_compression_lock", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_guards:require_target_advanceable`
fn require_target_advanceable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        call(
            world,
            "persistence.sqlite.authority._runtime_guards:require_not_executing",
            Args::new([conn.clone(), session_ids.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sid = thing_2;
            call(
                world,
                "persistence.sqlite.authority._runtime_guards:_require_transcript_unleased",
                Args::new([holder.clone(), conn.clone(), sid.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_guards:require_idle`
fn require_idle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sid = thing_2;
            let admissions = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status FROM session_admissions WHERE target_session_id=? AND status IN ('queued','started','unknown')"), Val::tuple([sid.clone()])])).await?, "fetchall", Args::default()).await?;
            let workers = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status FROM worker_executions WHERE session_id=? AND status IN ('registered','running','unknown')"), Val::tuple([sid.clone()])])).await?, "fetchall", Args::default()).await?;
            let states = set(world, {
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &list({
                        let mut all_6 = Vec::new();
                        all_6.extend(world.items(&admissions).await?);
                        all_6.extend(world.items(&workers).await?);
                        all_6
                    }),
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_3.push(item(world, &row, &Val::Int(0)).await?);
                }
                all_3
            })
            .await?;
            if contains(world, &states, &text("unknown")).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._runtime_guards:AuthorityRefusal",
                        Args::new([text("unknown_execution")]),
                    )
                    .await?,
                )
                .await);
            }
            if world.is_true(&states).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._runtime_guards:AuthorityRefusal",
                        Args::new([text("session_busy")]),
                    )
                    .await?,
                )
                .await);
            }
            call(
                world,
                "persistence.sqlite.authority._runtime_guards:_require_transcript_unleased",
                Args::new([holder.clone(), conn.clone(), sid.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_guards:require_branchable`
fn require_branchable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let mut sid = Val::None;
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            sid = thing_2;
            let admissions = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status FROM session_admissions WHERE target_session_id=? AND status IN ('started','unknown')"), Val::tuple([sid.clone()])])).await?, "fetchall", Args::default()).await?;
            let workers = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status FROM worker_executions WHERE session_id=? AND status IN ('registered','running','unknown')"), Val::tuple([sid.clone()])])).await?, "fetchall", Args::default()).await?;
            if {
                let mut found_3 = false;
                let mut each_5 = Each::of(
                    world,
                    &list({
                        let mut all_7 = Vec::new();
                        all_7.extend(world.items(&admissions).await?);
                        all_7.extend(world.items(&workers).await?);
                        all_7
                    }),
                )
                .await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    if equal(
                        world,
                        &item(world, &row, &Val::Int(0)).await?,
                        &text("unknown"),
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
                        "persistence.sqlite.authority._runtime_guards:AuthorityRefusal",
                        Args::new([text("unknown_execution")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut each_8 = Each::of(world, &session_ids).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            sid = thing_9;
            if world.is_true(&call(world, "persistence.sqlite.authority._runtime_guards:_ended_by_compression", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.authority._runtime_guards:_ENDED_ROW_SQL").await?, Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?])).await?).await? {
continue;
}
            let check_transcript_write_guards = world.look_up("persistence.sqlite.conversation._store.messages:_check_transcript_write_guards").await?;
            world
                .call(
                    &check_transcript_write_guards,
                    "__call__",
                    Args::new([holder.clone(), conn.clone(), sid.clone(), Val::None])
                        .with("reject_active_turn_lease", Val::Bool(false))
                        .with("reject_active_compression_lock", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_guards:has_active_branch_turn`
fn has_active_branch_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let mut sid = Val::None;
        let mut sql = Val::None;
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            sid = thing_2;
            let mut each_3 = Each::of(world, &Val::tuple([text("SELECT 1 FROM session_admissions WHERE target_session_id=? AND status='started' LIMIT 1"), text("SELECT 1 FROM worker_executions WHERE session_id=? AND status IN ('registered','running') LIMIT 1")])).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                sql = thing_4;
                if !world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([sql.clone(), Val::tuple([sid.clone()])]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?
                    .is_none()
                {
                    return Ok(Val::Bool(true));
                }
            }
        }
        let session_turn_lease_key_on_conn = world.look_up("persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn").await?;
        let turn_lease_row_sql = world
            .look_up("persistence.sqlite.conversation._store.messages_sql:_TURN_LEASE_ROW_SQL")
            .await?;
        let stale_holder = world
            .look_up("persistence.sqlite.conversation._store.messages_sql:_stale_holder")
            .await?;
        let now = call(world, "time:time", Args::default()).await?;
        let mut each_5 = Each::of(world, &session_ids).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            sid = thing_6;
            if world.is_true(&call(world, "persistence.sqlite.authority._runtime_guards:_ended_by_compression", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.authority._runtime_guards:_ENDED_ROW_SQL").await?, Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?])).await?).await? {
continue;
}
            let lease = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                turn_lease_row_sql.clone(),
                                Val::tuple([world
                                    .call(
                                        &session_turn_lease_key_on_conn,
                                        "__call__",
                                        Args::new([holder.clone(), conn.clone(), sid.clone()]),
                                    )
                                    .await?]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if !lease.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(
                                &stale_holder,
                                "__call__",
                                Args::new([lease.clone(), now.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite.authority._runtime_guards:active_turn_transcript_mark`
fn active_turn_transcript_mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let marks = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &session_ids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let sid = thing_3;
                let mut each_4 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT transcript_mark FROM session_admissions WHERE target_session_id=? AND status='started' AND transcript_mark IS NOT NULL"), Val::tuple([sid.clone()])])).await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    all_1.push(item(world, &row, &Val::Int(0)).await?);
                }
            }
            all_1
        });
        Ok(if world.is_true(&marks).await? {
            call(world, "builtins:min", Args::new([marks.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority._runtime_guards:_continuation_edges`
fn continuation_edges(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let edge = call(
            world,
            "persistence.sqlite.authority._runtime_guards:_non_continuation_child_sql",
            Args::new([text("child."), text("parent.id")]),
        )
        .await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &text("SELECT child.id FROM sessions parent JOIN sessions child ON child.parent_session_id=parent.id WHERE parent.id=? AND parent.end_reason='compression'\n"), &edge).await?, &text(" UNION SELECT parent.id FROM sessions child JOIN sessions parent ON parent.id=child.parent_session_id WHERE child.id=? AND parent.end_reason='compression'\n")).await?, &edge).await?, Val::tuple([sid.clone(), sid.clone()])])).await?, "fetchall", Args::default()).await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &Val::Int(0)).await?);
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.authority._runtime_guards:delete_targets`
fn delete_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let rule = locals.take("rule");
        let collect_delegate_child_ids = world
            .look_up("persistence.sqlite.conversation._store.sessions:_collect_delegate_child_ids")
            .await?;
        let json = world.look_up("json").await?;
        let chain_cap = world
            .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_CAP")
            .await?;
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let validate_local_lineage = world
            .look_up("persistence.sqlite.conversation._store.local_lineage:validate_local_lineage")
            .await?;
        let local_lineage_owner = world
            .look_up("persistence.sqlite.conversation._store.local:local_lineage_owner")
            .await?;
        let targets = set(world, vec![session_id.clone()]).await?;
        let owner = world
            .call(
                &local_lineage_owner,
                "__call__",
                Args::new([conn.clone(), session_id.clone()]),
            )
            .await?;
        world
            .call(&targets, "add", Args::new([owner.clone()]))
            .await?;
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([op(world, Op::Add, &policy_prefix, &owner).await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !saved.is_none() {
            let receipt = world
                .call(
                    &json,
                    "loads",
                    Args::new([item(world, &saved, &Val::Int(0)).await?]),
                )
                .await?;
            world
                .call(
                    &validate_local_lineage,
                    "__call__",
                    Args::new([conn.clone(), receipt.clone()]),
                )
                .await?;
            world
                .call(
                    &targets,
                    "update",
                    Args::new([world
                        .call(
                            &receipt,
                            "get",
                            Args::new([text("lineage"), list(vec![session_id.clone()])]),
                        )
                        .await?]),
                )
                .await?;
        }
        let same_history_owner = world
            .look_up("persistence.sqlite.authority._binding_history:same_history_owner")
            .await?;
        let anchor = world
            .call(
                &world.name("builtins:dict")?,
                "fromkeys",
                Args::new([targets.clone(), session_id.clone()]),
            )
            .await?;
        let mut frontier = call(world, "builtins:list", Args::new([targets.clone()])).await?;
        let mut sid = Val::None;
        let mut nxt = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([chain_cap.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let found = NewDict::default().done();
            let mut each_3 = Each::of(world, &frontier).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                sid = thing_4;
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.authority._runtime_guards:_continuation_edges",
                        Args::new([conn.clone(), sid.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    nxt = thing_6;
                    if (!contains(world, &targets, &nxt).await?)
                        && (!contains(world, &found, &nxt).await?)
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &same_history_owner,
                                        "__call__",
                                        Args::new([
                                            conn.clone(),
                                            item(world, &anchor, &sid).await?,
                                            nxt.clone(),
                                            rule.clone(),
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?
                    {
                        put_item(world, &found, &nxt, item(world, &anchor, &sid).await?).await?;
                    }
                }
            }
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &collect_delegate_child_ids,
                        "__call__",
                        Args::new([conn.clone(), frontier.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                sid = thing_8;
                if !contains(world, &targets, &sid).await? {
                    world
                        .call(&found, "setdefault", Args::new([sid.clone(), sid.clone()]))
                        .await?;
                }
            }
            if !world.is_true(&found).await? {
                break;
            }
            world
                .call(&anchor, "update", Args::new([found.clone()]))
                .await?;
            world
                .call(&targets, "update", Args::new([found.clone()]))
                .await?;
            frontier = call(world, "builtins:list", Args::new([found.clone()])).await?;
        }
        Ok(list({
            let mut all_9 = Vec::new();
            all_9.push(session_id.clone());
            all_9.extend(
                world
                    .items(
                        &call(
                            world,
                            "builtins:sorted",
                            Args::new([op(
                                world,
                                Op::Sub,
                                &targets,
                                &set(world, vec![session_id.clone()]).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_9
        }))
    })
}

/// `persistence.sqlite.authority._runtime_guards:delete_footprint`
fn delete_footprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let owner = locals.take("owner");
        let mut targets = Val::None;
        let mut children = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            targets = call(
                world,
                "persistence.sqlite.authority._runtime_guards:delete_targets",
                Args::new([conn.clone(), session_id.clone(), owner.clone()]),
            )
            .await?;
            children = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str(
                                        "SELECT id FROM sessions WHERE parent_session_id IN (",
                                    );
                                    shown_4 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &text(","),
                                                "join",
                                                Args::new([op(
                                                    world,
                                                    Op::Mul,
                                                    &text("?"),
                                                    &call(
                                                        world,
                                                        "builtins:len",
                                                        Args::new([targets.clone()]),
                                                    )
                                                    .await?,
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_4.push_str(")");
                                    Val::from(shown_4)
                                },
                                targets.clone(),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([
            targets.clone(),
            list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &children).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let row = thing_7;
                    all_5.push(item(world, &row, &Val::Int(0)).await?);
                }
                all_5
            }),
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._runtime_guards:_ended_by_compression",
        ended_by_compression
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:require_not_executing",
        require_not_executing
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:_require_transcript_unleased",
        require_transcript_unleased
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:require_target_advanceable",
        require_target_advanceable
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:require_idle",
        require_idle
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:require_branchable",
        require_branchable
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:has_active_branch_turn",
        has_active_branch_turn
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:active_turn_transcript_mark",
        active_turn_transcript_mark
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:_continuation_edges",
        continuation_edges
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:delete_targets",
        delete_targets
    ),
    code!(
        "persistence.sqlite.authority._runtime_guards:delete_footprint",
        delete_footprint
    ),
];
