//! `persistence.sqlite.authority.subagents` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority.subagents:_record`
fn record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let [
            part_1,
            part_2,
            part_3,
            part_4,
            part_5,
            part_6,
            part_7,
            part_8,
            part_9,
            part_10,
        ] = unpack(world, &row).await?;
        let sid = part_1;
        let state = part_2;
        let pinned = part_3;
        let cause = part_4;
        let pid = part_5;
        let started = part_6;
        let raw = part_7;
        let created = part_8;
        let updated = part_9;
        let expires = part_10;
        call(
            world,
            "persistence.sqlite.authority.subagents:SubagentRecord",
            Args::default()
                .with("subagent_id", sid.clone())
                .with(
                    "state",
                    call(
                        world,
                        "persistence.sqlite.authority.subagents:SubagentState",
                        Args::new([state.clone()]),
                    )
                    .await?,
                )
                .with(
                    "pinned",
                    call(world, "builtins:bool", Args::new([pinned.clone()])).await?,
                )
                .with("stop_cause", cause.clone())
                .with("owner_pid", pid.clone())
                .with("owner_started_at", started.clone())
                .with(
                    "document",
                    call(
                        world,
                        "json:loads",
                        Args::new([{
                            let first_11 = raw.clone();
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                text("{}")
                            }
                        }]),
                    )
                    .await?,
                )
                .with("created_at", created.clone())
                .with("updated_at", updated.clone())
                .with("expires_at", expires.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:_row`
fn row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let got = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str("SELECT ");
                                shown_1 += &shown(
                                    world,
                                    &world
                                        .look_up("persistence.sqlite.authority.subagents:_COLUMNS")
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_1.push_str(" FROM resumable_subagents WHERE subagent_id=?");
                                Val::from(shown_1)
                            },
                            Val::tuple([sid.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if got.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.authority.subagents:_record",
                Args::new([call(world, "builtins:tuple", Args::new([got.clone()])).await?]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.authority.subagents:_rows`
fn rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sql = locals.take("sql");
        let params = locals.take("params");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                                .await?,
                            "fetchall",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(
                        call(
                            world,
                            "persistence.sqlite.authority.subagents:_record",
                            Args::new([
                                call(world, "builtins:tuple", Args::new([row.clone()])).await?
                            ]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:_upsert`
fn upsert(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let write = locals.take("write");
        let now = locals.take("now");
        let previous = locals.take("previous");
        let record = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&write, "document").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !(!contains(
                    world,
                    &world
                        .look_up("persistence.sqlite.authority.subagents:_RUN_ONLY")
                        .await?,
                    &k,
                )
                .await?)
                {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        };
        let mut state = call(
            world,
            "persistence.sqlite.authority.subagents:SubagentState",
            Args::new([world.get(&write, "state").await?]),
        )
        .await?;
        let mut pinned = world.get(&write, "pinned").await?;
        let cancel = if !previous.is_none() {
            world
                .call(
                    &world.get(&previous, "document").await?,
                    "get",
                    Args::new([text("auto_cancel")]),
                )
                .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&cancel, &world.name("builtins:dict")?)
            .await?
        {
            if equal(
                world,
                &state,
                &world
                    .get(
                        &world
                            .look_up("persistence.sqlite.authority.subagents:SubagentState")
                            .await?,
                        "RUNNING",
                    )
                    .await?,
            )
            .await?
            {
                put_item(world, &record, &text("auto_cancel"), cancel.clone()).await?;
            } else if equal(
                world,
                &state,
                &world
                    .get(
                        &world
                            .look_up("persistence.sqlite.authority.subagents:SubagentState")
                            .await?,
                        "RESUMABLE",
                    )
                    .await?,
            )
            .await?
            {
                state = call(
                    world,
                    "persistence.sqlite.authority.subagents:SubagentState",
                    Args::new([item(world, &cancel, &text("state")).await?]),
                )
                .await?;
                pinned = {
                    let first_6 = pinned.clone();
                    if world.is_true(&first_6).await? {
                        Val::Bool(!equal(world, &state, &world.get(&world.look_up("persistence.sqlite.authority.subagents:SubagentState").await?, "STOPPED").await?).await?)
                    } else {
                        first_6
                    }
                };
                world
                    .call(&record, "pop", Args::new([text("auto_gave_up"), Val::None]))
                    .await?;
                world
                    .call(
                        &record,
                        "update",
                        Args::default()
                            .with("auto_promised", Val::Bool(false))
                            .with("auto_note", item(world, &cancel, &text("note")).await?),
                    )
                    .await?;
            }
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO resumable_subagents (subagent_id, state, pinned, stop_cause, owner_pid, owner_started_at,\n               record_json, created_at, updated_at, expires_at) VALUES (?,?,?,?,?,?,?,?,?,?)\n           ON CONFLICT(subagent_id) DO UPDATE SET state=excluded.state, pinned=excluded.pinned,\n               stop_cause=excluded.stop_cause, owner_pid=excluded.owner_pid,\n               owner_started_at=excluded.owner_started_at, record_json=excluded.record_json,\n               updated_at=excluded.updated_at, expires_at=excluded.expires_at"), Val::tuple([sid.clone(), world.get(&state, "value").await?, call(world, "builtins:int", Args::new([pinned.clone()])).await?, world.get(&write, "stop_cause").await?, world.get(&write, "owner_pid").await?, world.get(&write, "owner_started_at").await?, call(world, "json:dumps", Args::new([record.clone()]).with("ensure_ascii", Val::Bool(false)).with("default", world.name("builtins:str")?)).await?, now.clone(), now.clone(), world.get(&write, "expires_at").await?])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:_apply_limits`
fn apply_limits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let limits = locals.take("limits");
        let now = locals.take("now");
        world.call(&conn, "execute", Args::new([text("UPDATE resumable_subagents SET pinned=0, state='expired' WHERE expires_at IS NOT NULL AND expires_at <= ? AND state IN ('resumable','completed','stopped','superseded')"), Val::tuple([now.clone()])])).await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("DELETE FROM resumable_subagents WHERE state='expired' AND updated_at < ? AND NOT COALESCE((");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:OWED_SQL").await?, ' ', "").await?;
shown_1.push_str("), 0)");
Val::from(shown_1) }, Val::tuple([op(world, Op::Sub, &op(world, Op::Sub, &now, &world.look_up("persistence.sqlite.authority.subagents:SUBAGENT_EXPIRED_RETENTION_SECONDS").await?).await?, &op(world, Op::Mul, &world.get(&limits, "ttl_hours").await?, &Val::Int(3600)).await?).await?])])).await?;
        world.call(&conn, "execute", Args::new([text("UPDATE resumable_subagents SET pinned=0 WHERE pinned=1 AND subagent_id NOT IN (\n                        SELECT subagent_id FROM resumable_subagents WHERE pinned=1\n                        ORDER BY updated_at DESC LIMIT ?)"), Val::tuple([call(world, "builtins:max", Args::new([world.get(&limits, "max_resumable").await?, Val::Int(0)])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:_note`
fn note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let state = locals.take("state");
        let note = locals.take("note");
        let now = locals.take("now");
        let from_states = locals.take("from_states");
        let unpin = locals.take("unpin");
        let unstarted_claim = locals.take("unstarted_claim");
        let marks = world
            .call(
                &text(","),
                "join",
                Args::new([op(
                    world,
                    Op::Mul,
                    &text("?"),
                    &call(world, "builtins:len", Args::new([from_states.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        let debt = if contains(
            world,
            &world
                .look_up("persistence.sqlite.authority.subagents:_CANCEL_STATES")
                .await?,
            &state,
        )
        .await?
        {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(", ");
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("persistence.sqlite.authority.subagents:CANCEL_DEBT")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        let mut sets = {
            let mut shown_2 = String::new();
            shown_2.push_str("record_json=json_remove(json_set(record_json, '$.auto_note', ?");
            shown_2 += &shown(world, &debt, ' ', "").await?;
            shown_2.push_str("), '$.auto_claim'), updated_at=?");
            Val::from(shown_2)
        };
        if world.is_true(&state).await? {
            sets = change(
                world,
                Op::Add,
                &sets,
                &op(
                    world,
                    Op::Add,
                    &text(", state=?"),
                    &if world.is_true(&unpin).await? {
                        text(", pinned=0")
                    } else {
                        text("")
                    },
                )
                .await?,
            )
            .await?;
        }
        let claimed = if world.is_true(&unstarted_claim).await? {
            text(" OR (state='claimed' AND json_extract(record_json, '$.auto_claim') IS NOT NULL)")
        } else {
            text("")
        };
        let params = list({
            let mut all_3 = Vec::new();
            all_3.push(note.clone());
            all_3.push(now.clone());
            all_3.extend(
                world
                    .items(&if world.is_true(&state).await? {
                        list(vec![
                            world
                                .get(
                                    &call(
                                        world,
                                        "persistence.sqlite.authority.subagents:SubagentState",
                                        Args::new([state.clone()]),
                                    )
                                    .await?,
                                    "value",
                                )
                                .await?,
                        ])
                    } else {
                        list(vec![])
                    })
                    .await?,
            );
            all_3.push(sid.clone());
            all_3.extend(world.items(&world.iterator(&list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &from_states).await?;
while let Some(thing_6) = each_5.next(world).await? {
let s = thing_6;
all_4.push(world.get(&call(world, "persistence.sqlite.authority.subagents:SubagentState", Args::new([s.clone()])).await?, "value").await?);
}
all_4 })).await?).await?);
            all_3
        });
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .get(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    {
                                        let mut shown_7 = String::new();
                                        shown_7.push_str("UPDATE resumable_subagents SET ");
                                        shown_7 += &shown(world, &sets, ' ', "").await?;
                                        shown_7.push_str(" WHERE subagent_id=? AND (state IN (");
                                        shown_7 += &shown(world, &marks, ' ', "").await?;
                                        shown_7.push_str(")");
                                        shown_7 += &shown(world, &claimed, ' ', "").await?;
                                        shown_7.push_str(")");
                                        Val::from(shown_7)
                                    },
                                    params.clone(),
                                ]),
                            )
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

/// `persistence.sqlite.authority.subagents:_cancel_expired`
fn cancel_expired(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let note = locals.take("note");
        let now = locals.take("now");
        Ok(Val::Bool(equal(world, &world.get(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("UPDATE resumable_subagents SET record_json=json_set(record_json, '$.auto_note', ?, ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:CANCEL_DEBT").await?, ' ', "").await?;
shown_1.push_str("), updated_at=? WHERE subagent_id=? AND state='expired' AND ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:OWED_SQL").await?, ' ', "").await?;
Val::from(shown_1) }, Val::tuple([note.clone(), now.clone(), sid.clone()])])).await?, "rowcount").await?, &Val::Int(1)).await?))
    })
}

/// `persistence.sqlite.authority.subagents:_cancel_manual_claim`
fn cancel_manual_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let state = locals.take("state");
        let note = locals.take("note");
        let now = locals.take("now");
        Ok(Val::Bool(equal(world, &world.get(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("UPDATE resumable_subagents SET record_json=json_set(record_json, ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:_SET_CANCEL").await?, ' ', "").await?;
shown_1.push_str("), updated_at=? WHERE subagent_id=? AND state='claimed' AND json_extract(record_json, '$.auto_claim') IS NULL");
Val::from(shown_1) }, Val::tuple([world.get(&call(world, "persistence.sqlite.authority.subagents:SubagentState", Args::new([state.clone()])).await?, "value").await?, note.clone(), now.clone(), sid.clone()])])).await?, "rowcount").await?, &Val::Int(1)).await?))
    })
}

/// `persistence.sqlite.authority.subagents:_superseded_reason`
fn superseded_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let parent_sid = locals.take("parent_sid");
        let step = world.closure(
            "persistence.sqlite.authority.subagents:_superseded_reason.<locals>.step",
            &[],
            superseded_reason_step,
            vec![Param {
                name: "current",
                kind: "",
                default: None,
            }],
            &[("conn", &conn)],
        );
        let chain = {
            let first_1 = call(
                world,
                "persistence.sqlite.authority.subagents:_walk_compression_chain",
                Args::new([parent_sid.clone(), step.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![parent_sid.clone()])
            }
        };
        let tip = world
            .call(
                &world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([
                            text("SELECT ended_at, end_reason FROM sessions WHERE id=?"),
                            Val::tuple([item(world, &chain, &Val::Int(-1)).await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if tip.is_none() {
            return call(
                world,
                "persistence.sqlite.authority.subagents:parent_superseded_note",
                Args::new([Val::None]).with("tip_exists", Val::Bool(false)),
            )
            .await;
        }
        call(
            world,
            "persistence.sqlite.authority.subagents:parent_superseded_note",
            Args::new([if !item(world, &tip, &Val::Int(0)).await?.is_none() {
                item(world, &tip, &Val::Int(1)).await?
            } else {
                Val::None
            }])
            .with("tip_exists", Val::Bool(true)),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:_superseded_reason.<locals>.step`
fn superseded_reason_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        let conn = locals.shared("conn");
        let row = world
            .call(
                &world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([
                            world
                                .look_up("persistence.sqlite.authority.subagents:_CHAIN_STEP_SQL")
                                .await?,
                            Val::tuple([current.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            {
                let new_1 = NewDict::default();
                new_1.put(text("id"), item(world, &row, &Val::Int(0)).await?);
                new_1.done()
            }
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.authority.subagents:_unstarted_auto_claim`
fn unstarted_auto_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        Ok({
            let first_1 = Val::Bool(
                equal(
                    world,
                    &world.get(&record, "state").await?,
                    &world
                        .get(
                            &world
                                .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                .await?,
                            "CLAIMED",
                        )
                        .await?,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world.get(&record, "document").await?,
                            "get",
                            Args::new([text("auto_claim")]),
                        )
                        .await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.authority.subagents:_attempts`
fn attempts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        call(
            world,
            "builtins:int",
            Args::new([{
                let first_1 = call(
                    world,
                    "persistence.sqlite.authority.subagents:cast",
                    Args::new([
                        world
                            .look_up("persistence.sqlite.authority.subagents:Any")
                            .await?,
                        world
                            .call(
                                &world.get(&record, "document").await?,
                                "get",
                                Args::new([text("auto_attempts")]),
                            )
                            .await?,
                    ]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:_refund`
fn refund(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        world.call(&conn, "execute", Args::new([text("UPDATE resumable_subagents SET record_json=json_set(record_json, '$.auto_attempts', MAX(COALESCE(json_extract(record_json, '$.auto_attempts'), 1) - 1, 0)) WHERE subagent_id=?"), Val::tuple([sid.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:_insert_completion`
fn insert_completion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let completion = locals.take("completion");
        let now = locals.take("now");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&completion, "event").await?,
                world.get(&completion, "result").await?,
            ]),
        )
        .await?;
        let evt = part_1;
        let result = part_2;
        let task = {
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &Val::tuple([
                    text("goal"),
                    text("goals"),
                    text("context"),
                    text("toolsets"),
                    text("role"),
                    text("model"),
                    text("is_batch"),
                ]),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let k = thing_5;
                new_3.put(
                    k.clone(),
                    world.call(&evt, "get", Args::new([k.clone()])).await?,
                );
            }
            new_3.done()
        };
        let inserted = world.call(&conn, "execute", Args::new([text("INSERT INTO async_delegations (delegation_id, origin_session, origin_ui_session_id, parent_session_id, state, dispatched_at, completed_at, updated_at, event_json, result_json, delivery_state, delivery_attempts, owner_pid, owner_started_at, task_json, origin_session_id) VALUES (?, ?, ?, ?, 'failed', ?, ?, ?, ?, ?, 'pending', 0, ?, ?, ?, ?) ON CONFLICT(delegation_id) DO NOTHING"), Val::tuple([item(world, &evt, &text("delegation_id")).await?, { let first_6 = world.call(&evt, "get", Args::new([text("session_key")])).await?;
if world.is_true(&first_6).await? { first_6 } else { text("") } }, { let first_7 = world.call(&evt, "get", Args::new([text("origin_ui_session_id")])).await?;
if world.is_true(&first_7).await? { first_7 } else { text("") } }, world.call(&evt, "get", Args::new([text("parent_session_id")])).await?, { let first_8 = world.call(&evt, "get", Args::new([text("dispatched_at")])).await?;
if world.is_true(&first_8).await? { first_8 } else { now.clone() } }, { let first_9 = world.call(&evt, "get", Args::new([text("completed_at")])).await?;
if world.is_true(&first_9).await? { first_9 } else { now.clone() } }, now.clone(), call(world, "json:dumps", Args::new([evt.clone()])).await?, call(world, "json:dumps", Args::new([result.clone()])).await?, world.get(&completion, "owner_pid").await?, world.get(&completion, "owner_started_at").await?, call(world, "json:dumps", Args::new([task.clone()])).await?, { let first_10 = world.call(&evt, "get", Args::new([text("origin_session_id")])).await?;
if world.is_true(&first_10).await? { first_10 } else { text("") } }])])).await?;
        if !equal(
            world,
            &world.get(&inserted, "rowcount").await?,
            &Val::Int(1),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority.subagents:AuthorityRefusal",
                    Args::new([text("admission_conflict")]).with("field", text("delegation_id")),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:recover_subagents`
fn recover_subagents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let recoveries = locals.take("recoveries");
        let limits = locals.take("limits");
        let now = locals.take("now");
        let mut each_1 = Each::of(world, &recoveries).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let recovery = thing_2;
            let row = call(
                world,
                "persistence.sqlite.authority.subagents:_row",
                Args::new([conn.clone(), world.get(&recovery, "subagent_id").await?]),
            )
            .await?;
            if row.is_none()
                || (!contains(
                    world,
                    &Val::tuple([
                        world
                            .get(
                                &world
                                    .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                    .await?,
                                "RUNNING",
                            )
                            .await?,
                        world
                            .get(
                                &world
                                    .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                    .await?,
                                "CLAIMED",
                            )
                            .await?,
                    ]),
                    &world.get(&row, "state").await?,
                )
                .await?)
                || (!equal(
                    world,
                    &Val::tuple([
                        world.get(&row, "owner_pid").await?,
                        world.get(&row, "owner_started_at").await?,
                    ]),
                    &Val::tuple([
                        world.get(&recovery, "owner_pid").await?,
                        world.get(&recovery, "owner_started_at").await?,
                    ]),
                )
                .await?)
            {
                continue;
            }
            call(
                world,
                "persistence.sqlite.authority.subagents:_upsert",
                Args::new([
                    conn.clone(),
                    world.get(&recovery, "subagent_id").await?,
                    world.get(&recovery, "write").await?,
                    now.clone(),
                    row.clone(),
                ]),
            )
            .await?;
            if !limits.is_none() {
                call(
                    world,
                    "persistence.sqlite.authority.subagents:_apply_limits",
                    Args::new([conn.clone(), limits.clone(), now.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:_at`
fn at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = locals.take("now");
        Ok(if now.is_none() {
            call(world, "time:time", Args::default()).await?
        } else {
            now.clone()
        })
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs._ledger_write`
fn subagent_ledger_verbs_ledger_write(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs._ledger_read`
fn subagent_ledger_verbs_ledger_read(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs._subagent_write`
fn subagent_ledger_verbs_subagent_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fn_ = locals.take("fn");
        let gone = locals.take("gone");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.authority.subagents:translated",
                Args::default(),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(&this, "_ledger_write", Args::new([fn_.clone()]))
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.authority.subagents:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("resumable subagent record skipped: %s is gone"),
                                world.get(&this, "_store.store_path.parent").await?,
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(gone.clone()));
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

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs._subagent_read`
fn subagent_ledger_verbs_subagent_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let read = locals.take("read");
        let gone = locals.take("gone");
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.authority.subagents:translated",
                Args::default(),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(&this, "_ledger_read", Args::new([read.clone()]))
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(gone.clone()));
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

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_subagent`
fn subagent_ledger_verbs_get_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        world.call(&this, "_subagent_read", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_subagent.<locals>.<lambda>", &[], subagent_ledger_verbs_get_subagent_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("subagent_id", &subagent_id)])])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_subagent.<locals>.<lambda>`
fn subagent_ledger_verbs_get_subagent_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let subagent_id = locals.shared("subagent_id");
        Ok(call(
            world,
            "persistence.sqlite.authority.subagents:_row",
            Args::new([conn.clone(), subagent_id.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_inflight_subagents`
fn subagent_ledger_verbs_list_inflight_subagents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "_subagent_read", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_inflight_subagents.<locals>.<lambda>", &[], subagent_ledger_verbs_list_inflight_subagents_lambda, vec![Param { name: "conn", kind: "", default: None }], &[]), Val::tuple([])])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_inflight_subagents.<locals>.<lambda>`
fn subagent_ledger_verbs_list_inflight_subagents_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok(call(
            world,
            "persistence.sqlite.authority.subagents:_rows",
            Args::new([conn.clone(), {
                let mut shown_1 = String::new();
                shown_1.push_str("SELECT ");
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("persistence.sqlite.authority.subagents:_COLUMNS")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" FROM resumable_subagents WHERE state IN ('running','claimed')");
                Val::from(shown_1)
            }]),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_continuable_subagents`
fn subagent_ledger_verbs_list_continuable_subagents(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let unit_id = locals.shared("unit_id");
        world.call(&this, "_subagent_read", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_continuable_subagents.<locals>.<lambda>", &[], subagent_ledger_verbs_list_continuable_subagents_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("unit_id", &unit_id)]), Val::tuple([])])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_continuable_subagents.<locals>.<lambda>`
fn subagent_ledger_verbs_list_continuable_subagents_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let unit_id = locals.shared("unit_id");
        Ok(call(world, "builtins:tuple", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT subagent_id FROM resumable_subagents WHERE state='resumable' AND COALESCE(json_extract(record_json, '$.unit_id'), json_extract(record_json, '$.delegation_id'))=? ORDER BY created_at"), Val::tuple([unit_id.get()])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let [part_4] = unpack(world, &thing_3).await?;
let sid = part_4;
all_1.push(sid.clone());
}
all_1 })])).await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_pinned_subagents`
fn subagent_ledger_verbs_list_pinned_subagents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let max_resumable = locals.take("max_resumable");
        let now = locals.take("now");
        world
            .call(
                &world.get(&this, "_store").await?,
                "require_open",
                Args::default(),
            )
            .await?;
        let db = world.get(&this, "_store.store_path").await?;
        let mut conn = Val::None;
        let mut done_1 = block(async {
            conn = call(
                world,
                "persistence.sqlite.authority.subagents:connect_tracked",
                Args::new([call(
                    world,
                    "persistence.sqlite.authority.subagents:read_only_db_uri",
                    Args::new([db.clone()]),
                )
                .await?])
                .with("tracking_path", db.clone())
                .with("uri", Val::Bool(true))
                .with("timeout", Val::Float(2.0)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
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
        let mut done_3 = block(async {
return Ok(Flow::Return(call(world, "persistence.sqlite.authority.subagents:_rows", Args::new([conn.clone(), { let mut shown_4 = String::new();
shown_4.push_str("SELECT ");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:_COLUMNS").await?, ' ', "").await?;
shown_4.push_str(" FROM resumable_subagents WHERE pinned=1 AND state IN ('resumable','superseded','running','claimed') AND (expires_at IS NULL OR expires_at > ?) ORDER BY updated_at DESC LIMIT ?");
Val::from(shown_4) }, Val::tuple([call(world, "persistence.sqlite.authority.subagents:_at", Args::new([now.clone()])).await?, call(world, "builtins:max", Args::new([max_resumable.clone(), Val::Int(0)])).await?])])).await?));
}).await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.look_up("sqlite3:Error").await?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::tuple([])));
                })
                .await;
            }
        }
        block(async {
            world.call(&conn, "close", Args::default()).await?;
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

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_auto_resume_candidates`
fn subagent_ledger_verbs_list_auto_resume_candidates(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owed_only = locals.shared("owed_only");
        world.call(&this, "_subagent_read", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_auto_resume_candidates.<locals>.<lambda>", &[], subagent_ledger_verbs_list_auto_resume_candidates_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("owed_only", &owed_only)]), Val::tuple([])])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_auto_resume_candidates.<locals>.<lambda>`
fn subagent_ledger_verbs_list_auto_resume_candidates_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let owed_only = locals.shared("owed_only");
        Ok(call(world, "persistence.sqlite.authority.subagents:_rows", Args::new([conn.clone(), op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_1 = String::new();
shown_1.push_str("SELECT ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:_COLUMNS").await?, ' ', "").await?;
shown_1.push_str(" FROM resumable_subagents WHERE (state='resumable' OR (state='expired' AND ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:OWED_SQL").await?, ' ', "").await?;
shown_1.push_str("))");
Val::from(shown_1) }, &if world.is_true(&owed_only.get()).await? { { let mut shown_2 = String::new();
shown_2.push_str(" AND ");
shown_2 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:OWED_SQL").await?, ' ', "").await?;
Val::from(shown_2) } } else { text("") }).await?, &text(" ORDER BY updated_at")).await?])).await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.has_owed_subagents`
fn subagent_ledger_verbs_has_owed_subagents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "_store").await?,
                "require_open",
                Args::default(),
            )
            .await?;
        let db = world.get(&this, "_store.store_path").await?;
        if !(world
            .is_true(&world.call(&db, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
let conn = call(world, "persistence.sqlite.authority.subagents:connect_tracked", Args::new([call(world, "persistence.sqlite.authority.subagents:read_only_db_uri", Args::new([db.clone()])).await?]).with("uri", Val::Bool(true)).with("timeout", Val::Float(5.0)).with("tracking_path", db.clone())).await?;
let done_2 = block(async {
return Ok(Flow::Return(Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT 1 FROM resumable_subagents WHERE state IN ('resumable','expired') AND ");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:OWED_SQL").await?, ' ', "").await?;
shown_3.push_str(" LIMIT 1");
Val::from(shown_3) }])).await?, "fetchone", Args::default()).await?.is_none())));
}).await;
block(async {
world.call(&conn, "close", Args::default()).await?;
Ok(Flow::Next)
}).await?;
match done_2? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.look_up("sqlite3:Error").await?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_waiting_subagents`
fn subagent_ledger_verbs_list_waiting_subagents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.shared("now");
        world.call(&this, "_subagent_read", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_waiting_subagents.<locals>.<lambda>", &[], subagent_ledger_verbs_list_waiting_subagents_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("now", &now)]), Val::tuple([])])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_waiting_subagents.<locals>.<lambda>`
fn subagent_ledger_verbs_list_waiting_subagents_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.shared("now");
        Ok(call(
            world,
            "persistence.sqlite.authority.subagents:_rows",
            Args::new([
                conn.clone(),
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("SELECT ");
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("persistence.sqlite.authority.subagents:_COLUMNS")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" FROM resumable_subagents WHERE state='resumable' AND ");
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("persistence.sqlite.authority.subagents:OWED_SQL")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(" AND (expires_at IS NULL OR expires_at > ?)");
                    Val::from(shown_1)
                },
                Val::tuple([call(
                    world,
                    "persistence.sqlite.authority.subagents:_at",
                    Args::new([now.get()]),
                )
                .await?]),
            ]),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.subagent_parent_superseded`
fn subagent_ledger_verbs_subagent_parent_superseded(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let parent_session_id = locals.shared("parent_session_id");
        world.call(&this, "_subagent_read", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.subagent_parent_superseded.<locals>.<lambda>", &[], subagent_ledger_verbs_subagent_parent_superseded_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("parent_session_id", &parent_session_id)])])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.subagent_parent_superseded.<locals>.<lambda>`
fn subagent_ledger_verbs_subagent_parent_superseded_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parent_session_id = locals.shared("parent_session_id");
        Ok(call(
            world,
            "persistence.sqlite.authority.subagents:_superseded_reason",
            Args::new([
                conn.clone(),
                call(world, "builtins:str", Args::new([parent_session_id.get()])).await?,
            ]),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_delegation_route`
fn subagent_ledger_verbs_get_delegation_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let delegation_id = locals.shared("delegation_id");
        let read = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_delegation_route.<locals>.read", &[], subagent_ledger_verbs_get_delegation_route_read, vec![Param { name: "conn", kind: "", default: None }], &[("delegation_id", &delegation_id)]);
        let got = world
            .call(&this, "_subagent_read", Args::new([read.clone()]))
            .await?;
        if got.is_none() {
            return Ok(Val::None);
        }
        let [
            part_1,
            part_2,
            part_3,
            part_4,
            part_5,
            part_6,
            part_7,
            part_8,
        ] = unpack(
            world,
            &call(world, "builtins:tuple", Args::new([got.clone()])).await?,
        )
        .await?;
        let origin = part_1;
        let origin_ui = part_2;
        let parent = part_3;
        let origin_sid = part_4;
        let task_json = part_5;
        let result_json = part_6;
        let dispatched_at = part_7;
        let updated_at = part_8;
        call(
            world,
            "persistence.sqlite.authority.subagents:DelegationRoute",
            Args::default()
                .with(
                    "delegation_id",
                    call(
                        world,
                        "persistence.sqlite.authority.subagents:DelegationId",
                        Args::new([
                            call(world, "builtins:str", Args::new([delegation_id.get()])).await?,
                        ]),
                    )
                    .await?,
                )
                .with("origin_session", origin.clone())
                .with("origin_ui_session_id", origin_ui.clone())
                .with("parent_session_id", parent.clone())
                .with("origin_session_id", {
                    let first_9 = origin_sid.clone();
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        text("")
                    }
                })
                .with(
                    "task",
                    if world.is_true(&task_json).await? {
                        call(world, "json:loads", Args::new([task_json.clone()])).await?
                    } else {
                        Val::None
                    },
                )
                .with(
                    "result",
                    if world.is_true(&result_json).await? {
                        call(world, "json:loads", Args::new([result_json.clone()])).await?
                    } else {
                        Val::None
                    },
                )
                .with("dispatched_at", dispatched_at.clone())
                .with("updated_at", updated_at.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_delegation_route.<locals>.read`
fn subagent_ledger_verbs_get_delegation_route_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let delegation_id = locals.shared("delegation_id");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT origin_session, origin_ui_session_id, parent_session_id, origin_session_id, task_json, result_json, dispatched_at, updated_at FROM async_delegations WHERE delegation_id=?"), Val::tuple([call(world, "builtins:str", Args::new([delegation_id.get()])).await?])])).await?, "fetchone", Args::default()).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.put_subagent`
fn subagent_ledger_verbs_put_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let write = locals.shared("write");
        let expected = locals.shared("expected");
        let limits = locals.shared("limits");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let do_ = world.closure(
            "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.put_subagent.<locals>._do",
            &[],
            subagent_ledger_verbs_put_subagent_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("at", &at),
                ("expected", &expected),
                ("limits", &limits),
                ("subagent_id", &subagent_id),
                ("write", &write),
            ],
        );
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &this,
                    "_subagent_write",
                    Args::new([do_.clone(), Val::Bool(false)]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.put_subagent.<locals>._do`
fn subagent_ledger_verbs_put_subagent_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let expected = locals.shared("expected");
        let limits = locals.shared("limits");
        let subagent_id = locals.shared("subagent_id");
        let write = locals.shared("write");
        let mut row = Val::None;
        if !equal(
            world,
            &{
                row = call(
                    world,
                    "persistence.sqlite.authority.subagents:_row",
                    Args::new([conn.clone(), subagent_id.get()]),
                )
                .await?;
                row.clone()
            },
            &expected.get(),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "persistence.sqlite.authority.subagents:_upsert",
            Args::new([
                conn.clone(),
                subagent_id.get(),
                write.get(),
                at.get(),
                row.clone(),
            ]),
        )
        .await?;
        if !limits.get().is_none() {
            call(
                world,
                "persistence.sqlite.authority.subagents:_apply_limits",
                Args::new([conn.clone(), limits.get(), at.get()]),
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.start_auto_resumed_run`
fn subagent_ledger_verbs_start_auto_resumed_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let write = locals.shared("write");
        let expected = locals.shared("expected");
        let owner_pid = locals.shared("owner_pid");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.start_auto_resumed_run.<locals>._do", &[], subagent_ledger_verbs_start_auto_resumed_run_do, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("expected", &expected), ("owner_pid", &owner_pid), ("subagent_id", &subagent_id), ("write", &write)]);
        world
            .call(
                &this,
                "_subagent_write",
                Args::new([
                    do_.clone(),
                    call(
                        world,
                        "persistence.sqlite.authority.subagents:AutoStart",
                        Args::default()
                            .with("written", Val::Bool(false))
                            .with("cancelled", Val::None),
                    )
                    .await?,
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.start_auto_resumed_run.<locals>._do`
fn subagent_ledger_verbs_start_auto_resumed_run_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let expected = locals.shared("expected");
        let owner_pid = locals.shared("owner_pid");
        let subagent_id = locals.shared("subagent_id");
        let write = locals.shared("write");
        let row = call(
            world,
            "persistence.sqlite.authority.subagents:_row",
            Args::new([conn.clone(), subagent_id.get()]),
        )
        .await?;
        let mut reason = Val::None;
        if !row.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority.subagents:_unstarted_auto_claim",
                        Args::new([row.clone()]),
                    )
                    .await?,
                )
                .await?
            && (equal(
                world,
                &world.get(&row, "owner_pid").await?,
                &owner_pid.get(),
            )
            .await?)
        {
            reason = call(
                world,
                "persistence.sqlite.authority.subagents:_superseded_reason",
                Args::new([
                    conn.clone(),
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(
                            world,
                            &world.get(&row, "document").await?,
                            &text("auto_claim"),
                        )
                        .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            if !world.is_true(&reason).await? {
                if !equal(world, &row, &expected.get()).await? {
                    return call(
                        world,
                        "persistence.sqlite.authority.subagents:AutoStart",
                        Args::default()
                            .with("written", Val::Bool(false))
                            .with("cancelled", Val::None),
                    )
                    .await;
                }
                call(
                    world,
                    "persistence.sqlite.authority.subagents:_upsert",
                    Args::new([
                        conn.clone(),
                        subagent_id.get(),
                        write.get(),
                        at.get(),
                        row.clone(),
                    ]),
                )
                .await?;
                return call(
                    world,
                    "persistence.sqlite.authority.subagents:AutoStart",
                    Args::default()
                        .with("written", Val::Bool(true))
                        .with("cancelled", Val::None),
                )
                .await;
            }
            call(
                world,
                "persistence.sqlite.authority.subagents:_note",
                Args::new([conn.clone(), subagent_id.get()])
                    .with(
                        "state",
                        world
                            .get(
                                &world
                                    .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                    .await?,
                                "SUPERSEDED",
                            )
                            .await?,
                    )
                    .with("note", reason.clone())
                    .with("now", at.get())
                    .with("from_states", Val::tuple([]))
                    .with("unstarted_claim", Val::Bool(true)),
            )
            .await?;
        } else if !row.is_none()
            && (contains(
                world,
                &Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                .await?,
                            "STOPPED",
                        )
                        .await?,
                    world
                        .get(
                            &world
                                .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                .await?,
                            "SUPERSEDED",
                        )
                        .await?,
                ]),
                &world.get(&row, "state").await?,
            )
            .await?)
        {
            reason = {
                let first_1 = world
                    .call(
                        &world.get(&row, "document").await?,
                        "get",
                        Args::new([text("auto_note")]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("its parent stopped it")
                }
            };
        } else {
            return call(
                world,
                "persistence.sqlite.authority.subagents:AutoStart",
                Args::default()
                    .with("written", Val::Bool(false))
                    .with("cancelled", {
                        let mut shown_2 = String::new();
                        shown_2 += &shown(
                            world,
                            &world
                                .look_up(
                                    "persistence.sqlite.authority.subagents:AUTO_RESUME_CANCELLED",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(": the record moved (");
                        shown_2 += &shown(
                            world,
                            &if world.is_true(&row).await? {
                                world.get(&row, "state.value").await?
                            } else {
                                text("gone")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(")");
                        Val::from(shown_2)
                    }),
            )
            .await;
        }
        call(
            world,
            "persistence.sqlite.authority.subagents:_refund",
            Args::new([conn.clone(), subagent_id.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.authority.subagents:AutoStart",
            Args::default()
                .with("written", Val::Bool(false))
                .with("cancelled", {
                    let mut shown_3 = String::new();
                    shown_3 += &shown(
                        world,
                        &world
                            .look_up("persistence.sqlite.authority.subagents:AUTO_RESUME_CANCELLED")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(": ");
                    shown_3 += &shown(world, &reason, ' ', "").await?;
                    Val::from(shown_3)
                }),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.checkpoint_subagent`
fn subagent_ledger_verbs_checkpoint_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let cwd = locals.shared("cwd");
        let repo_baselines = locals.shared("repo_baselines");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.checkpoint_subagent.<locals>._do", &[], subagent_ledger_verbs_checkpoint_subagent_do, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("cwd", &cwd), ("repo_baselines", &repo_baselines), ("subagent_id", &subagent_id)]);
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &this,
                    "_subagent_write",
                    Args::new([do_.clone(), Val::Bool(false)]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.checkpoint_subagent.<locals>._do`
fn subagent_ledger_verbs_checkpoint_subagent_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let cwd = locals.shared("cwd");
        let repo_baselines = locals.shared("repo_baselines");
        let subagent_id = locals.shared("subagent_id");
        Ok(Val::Bool(equal(world, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE resumable_subagents SET record_json=json_set(record_json, '$.cwd', ?, '$.repo_baselines', json(?)), updated_at=? WHERE subagent_id=? AND state='running'"), Val::tuple([cwd.get(), call(world, "json:dumps", Args::new([repo_baselines.get()])).await?, at.get(), subagent_id.get()])])).await?, "rowcount").await?, &Val::Int(1)).await?))
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.mark_subagents_gateway_shutdown`
fn subagent_ledger_verbs_mark_subagents_gateway_shutdown(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owner_pid = locals.shared("owner_pid");
        call(world, "builtins:int", Args::new([{ let first_1 = world.call(&this, "_subagent_write", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.mark_subagents_gateway_shutdown.<locals>.<lambda>", &[], subagent_ledger_verbs_mark_subagents_gateway_shutdown_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("owner_pid", &owner_pid)]), Val::Int(0)])).await?;
if world.is_true(&first_1).await? { first_1 } else { Val::Int(0) } }])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.mark_subagents_gateway_shutdown.<locals>.<lambda>`
fn subagent_ledger_verbs_mark_subagents_gateway_shutdown_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let owner_pid = locals.shared("owner_pid");
        Ok(world.get(&world.call(&conn, "execute", Args::new([text("UPDATE resumable_subagents SET stop_cause=? WHERE state='running' AND owner_pid=?"), Val::tuple([world.look_up("persistence.sqlite.authority.subagents:GATEWAY_SHUTDOWN").await?, owner_pid.get()])])).await?, "rowcount").await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.apply_subagent_limits`
fn subagent_ledger_verbs_apply_subagent_limits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let limits = locals.shared("limits");
        let subagent_id = locals.shared("subagent_id");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.apply_subagent_limits.<locals>._do", &[], subagent_ledger_verbs_apply_subagent_limits_do, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("limits", &limits), ("subagent_id", &subagent_id)]);
        world
            .call(&this, "_subagent_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.apply_subagent_limits.<locals>._do`
fn subagent_ledger_verbs_apply_subagent_limits_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let limits = locals.shared("limits");
        let subagent_id = locals.shared("subagent_id");
        call(
            world,
            "persistence.sqlite.authority.subagents:_apply_limits",
            Args::new([conn.clone(), limits.get(), at.get()]),
        )
        .await?;
        Ok(if subagent_id.get().is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.authority.subagents:_row",
                Args::new([conn.clone(), subagent_id.get()]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_subagent`
fn subagent_ledger_verbs_claim_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let expected_state = locals.shared("expected_state");
        let owner_pid = locals.shared("owner_pid");
        let owner_started_at = locals.shared("owner_started_at");
        let expected_promised = locals.shared("expected_promised");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        Ok(Val::Bool(equal(world, &world.call(&this, "_subagent_write", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_subagent.<locals>.<lambda>", &[], subagent_ledger_verbs_claim_subagent_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("expected_promised", &expected_promised), ("expected_state", &expected_state), ("owner_pid", &owner_pid), ("owner_started_at", &owner_started_at), ("subagent_id", &subagent_id)]), Val::Int(0)])).await?, &Val::Int(1)).await?))
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_subagent.<locals>.<lambda>`
fn subagent_ledger_verbs_claim_subagent_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let expected_promised = locals.shared("expected_promised");
        let expected_state = locals.shared("expected_state");
        let owner_pid = locals.shared("owner_pid");
        let owner_started_at = locals.shared("owner_started_at");
        let subagent_id = locals.shared("subagent_id");
        Ok(world.get(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("UPDATE resumable_subagents SET state='claimed', owner_pid=?, owner_started_at=?, updated_at=?, record_json=json_set(record_json, ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:CANCEL_DEBT").await?, ' ', "").await?;
shown_1.push_str(") WHERE subagent_id=? AND state=? AND (? IS NULL OR COALESCE(json_extract(record_json, '$.auto_promised'), 0) = ?)");
Val::from(shown_1) }, Val::tuple([owner_pid.get(), owner_started_at.get(), at.get(), subagent_id.get(), world.get(&call(world, "persistence.sqlite.authority.subagents:SubagentState", Args::new([expected_state.get()])).await?, "value").await?, expected_promised.get(), expected_promised.get()])])).await?, "rowcount").await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.hand_back_subagent`
fn subagent_ledger_verbs_hand_back_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let state = locals.shared("state");
        let promised = locals.shared("promised");
        let owner_pid = locals.shared("owner_pid");
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.hand_back_subagent.<locals>._do", &[], subagent_ledger_verbs_hand_back_subagent_do, vec![Param { name: "conn", kind: "", default: None }], &[("owner_pid", &owner_pid), ("promised", &promised), ("state", &state), ("subagent_id", &subagent_id)]);
        world
            .call(&this, "_subagent_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.hand_back_subagent.<locals>._do`
fn subagent_ledger_verbs_hand_back_subagent_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let owner_pid = locals.shared("owner_pid");
        let promised = locals.shared("promised");
        let state = locals.shared("state");
        let subagent_id = locals.shared("subagent_id");
        let mut target = world
            .get(
                &call(
                    world,
                    "persistence.sqlite.authority.subagents:SubagentState",
                    Args::new([state.get()]),
                )
                .await?,
                "value",
            )
            .await?;
        let mut hand_promised = promised.get();
        let [part_1, part_2] = unpack(
            world,
            &if !owner_pid.get().is_none() {
                Val::tuple([
                    text(" AND owner_pid=?"),
                    Val::tuple([subagent_id.get(), owner_pid.get()]),
                ])
            } else {
                Val::tuple([text(""), Val::tuple([subagent_id.get()])])
            },
        )
        .await?;
        let mine = part_1;
        let where_ = part_2;
        let got = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT json_extract(record_json, '$.auto_cancel.state'), json_extract(record_json, '$.auto_cancel.note') FROM resumable_subagents WHERE subagent_id=? AND state='claimed'");
shown_3 += &shown(world, &mine, ' ', "").await?;
Val::from(shown_3) }, where_.clone()])).await?, "fetchone", Args::default()).await?;
        if got.is_none() {
            return Ok(Val::None);
        }
        let [part_4, part_5, part_6] = unpack(
            world,
            &Val::tuple([text("record_json"), list(vec![]), text("")]),
        )
        .await?;
        let mut record_json = part_4;
        let mut params = part_5;
        let mut unpin = part_6;
        if world
            .is_true(&item(world, &got, &Val::Int(0)).await?)
            .await?
        {
            hand_promised = Val::Bool(false);
            if equal(world, &target, &text("resumable")).await? {
                let [part_7, part_8, part_9] = unpack(
                    world,
                    &Val::tuple([
                        item(world, &got, &Val::Int(0)).await?,
                        text("json_set(record_json, '$.auto_note', ?)"),
                        list(vec![item(world, &got, &Val::Int(1)).await?]),
                    ]),
                )
                .await?;
                target = part_7;
                record_json = part_8;
                params = part_9;
                unpin = if equal(world, &target, &text("stopped")).await? {
                    text(", pinned=0")
                } else {
                    text("")
                };
            }
        }
        if !hand_promised.is_none() {
            let [part_12, part_13] = unpack(
                world,
                &Val::tuple([
                    {
                        let mut shown_10 = String::new();
                        shown_10.push_str("json_set(");
                        shown_10 += &shown(world, &record_json, ' ', "").await?;
                        shown_10.push_str(", '$.auto_promised', json(?))");
                        Val::from(shown_10)
                    },
                    list({
                        let mut all_11 = Vec::new();
                        all_11.extend(world.items(&params).await?);
                        all_11.push(
                            call(
                                world,
                                "json:dumps",
                                Args::new([call(
                                    world,
                                    "builtins:bool",
                                    Args::new([hand_promised.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        );
                        all_11
                    }),
                ]),
            )
            .await?;
            record_json = part_12;
            params = part_13;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_14 = String::new();
                        shown_14
                            .push_str("UPDATE resumable_subagents SET record_json=json_remove(");
                        shown_14 += &shown(world, &record_json, ' ', "").await?;
                        shown_14.push_str(", '$.auto_claim', '$.auto_cancel'), state=?");
                        shown_14 += &shown(world, &unpin, ' ', "").await?;
                        shown_14.push_str(" WHERE subagent_id=? AND state='claimed'");
                        shown_14 += &shown(world, &mine, ' ', "").await?;
                        Val::from(shown_14)
                    },
                    Val::tuple({
                        let mut all_15 = Vec::new();
                        all_15.extend(world.items(&params).await?);
                        all_15.push(target.clone());
                        all_15.extend(world.items(&where_).await?);
                        all_15
                    }),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.note_subagent`
fn subagent_ledger_verbs_note_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let note = locals.shared("note");
        let state = locals.shared("state");
        let from_states = locals.shared("from_states");
        let unpin = locals.shared("unpin");
        let unstarted_claim = locals.shared("unstarted_claim");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        call(world, "builtins:bool", Args::new([world.call(&this, "_subagent_write", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.note_subagent.<locals>.<lambda>", &[], subagent_ledger_verbs_note_subagent_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("from_states", &from_states), ("note", &note), ("state", &state), ("subagent_id", &subagent_id), ("unpin", &unpin), ("unstarted_claim", &unstarted_claim)]), Val::Bool(false)])).await?])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.note_subagent.<locals>.<lambda>`
fn subagent_ledger_verbs_note_subagent_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let from_states = locals.shared("from_states");
        let note = locals.shared("note");
        let state = locals.shared("state");
        let subagent_id = locals.shared("subagent_id");
        let unpin = locals.shared("unpin");
        let unstarted_claim = locals.shared("unstarted_claim");
        Ok(call(
            world,
            "persistence.sqlite.authority.subagents:_note",
            Args::new([conn.clone(), subagent_id.get()])
                .with("state", state.get())
                .with("note", note.get())
                .with("now", at.get())
                .with("from_states", from_states.get())
                .with("unpin", unpin.get())
                .with("unstarted_claim", unstarted_claim.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_expired_subagent`
fn subagent_ledger_verbs_cancel_expired_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let note = locals.shared("note");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        call(world, "builtins:bool", Args::new([world.call(&this, "_subagent_write", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_expired_subagent.<locals>.<lambda>", &[], subagent_ledger_verbs_cancel_expired_subagent_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("note", &note), ("subagent_id", &subagent_id)]), Val::Bool(false)])).await?])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_expired_subagent.<locals>.<lambda>`
fn subagent_ledger_verbs_cancel_expired_subagent_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let note = locals.shared("note");
        let subagent_id = locals.shared("subagent_id");
        Ok(call(
            world,
            "persistence.sqlite.authority.subagents:_cancel_expired",
            Args::new([conn.clone(), subagent_id.get(), note.get(), at.get()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_manual_subagent_claim`
fn subagent_ledger_verbs_cancel_manual_subagent_claim(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let state = locals.shared("state");
        let note = locals.shared("note");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        call(world, "builtins:bool", Args::new([world.call(&this, "_subagent_write", Args::new([world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_manual_subagent_claim.<locals>.<lambda>", &[], subagent_ledger_verbs_cancel_manual_subagent_claim_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("note", &note), ("state", &state), ("subagent_id", &subagent_id)]), Val::Bool(false)])).await?])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_manual_subagent_claim.<locals>.<lambda>`
fn subagent_ledger_verbs_cancel_manual_subagent_claim_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let note = locals.shared("note");
        let state = locals.shared("state");
        let subagent_id = locals.shared("subagent_id");
        Ok(call(
            world,
            "persistence.sqlite.authority.subagents:_cancel_manual_claim",
            Args::new([conn.clone(), subagent_id.get()])
                .with("state", state.get())
                .with("note", note.get())
                .with("now", at.get()),
        )
        .await?)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_auto_resume`
fn subagent_ledger_verbs_claim_auto_resume(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let expected_attempts = locals.shared("expected_attempts");
        let parent_session_id = locals.take("parent_session_id");
        let owner_pid = locals.shared("owner_pid");
        let owner_started_at = locals.shared("owner_started_at");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let parent_sid = Shared::of(
            call(
                world,
                "builtins:str",
                Args::new([parent_session_id.clone()]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_auto_resume.<locals>._do", &[], subagent_ledger_verbs_claim_auto_resume_do, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("expected_attempts", &expected_attempts), ("owner_pid", &owner_pid), ("owner_started_at", &owner_started_at), ("parent_sid", &parent_sid), ("subagent_id", &subagent_id)]);
        world
            .call(
                &this,
                "_subagent_write",
                Args::new([
                    do_.clone(),
                    call(
                        world,
                        "persistence.sqlite.authority.subagents:AutoResumeClaim",
                        Args::default()
                            .with("record", Val::None)
                            .with("superseded", Val::None),
                    )
                    .await?,
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_auto_resume.<locals>._do`
fn subagent_ledger_verbs_claim_auto_resume_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let expected_attempts = locals.shared("expected_attempts");
        let owner_pid = locals.shared("owner_pid");
        let owner_started_at = locals.shared("owner_started_at");
        let parent_sid = locals.shared("parent_sid");
        let subagent_id = locals.shared("subagent_id");
        let row = call(
            world,
            "persistence.sqlite.authority.subagents:_row",
            Args::new([conn.clone(), subagent_id.get()]),
        )
        .await?;
        if row.is_none()
            || (!equal(
                world,
                &world.get(&row, "state").await?,
                &world
                    .get(
                        &world
                            .look_up("persistence.sqlite.authority.subagents:SubagentState")
                            .await?,
                        "RESUMABLE",
                    )
                    .await?,
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(
                            &world.get(&row, "document").await?,
                            "get",
                            Args::new([text("auto_off")]),
                        )
                        .await?,
                )
                .await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&row, "document").await?,
                            "get",
                            Args::new([text("auto_promised")]),
                        )
                        .await?,
                )
                .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority.subagents:_attempts",
                    Args::new([row.clone()]),
                )
                .await?,
                &expected_attempts.get(),
            )
            .await?)
            || (ordered(
                world,
                &expected_attempts.get(),
                &world
                    .look_up("persistence.sqlite.authority.subagents:AUTO_RESUME_MAX_ATTEMPTS")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return call(
                world,
                "persistence.sqlite.authority.subagents:AutoResumeClaim",
                Args::default()
                    .with("record", Val::None)
                    .with("superseded", Val::None),
            )
            .await;
        }
        let mut reason = Val::None;
        if world
            .is_true(&{
                reason = call(
                    world,
                    "persistence.sqlite.authority.subagents:_superseded_reason",
                    Args::new([conn.clone(), parent_sid.get()]),
                )
                .await?;
                reason.clone()
            })
            .await?
        {
            call(
                world,
                "persistence.sqlite.authority.subagents:_note",
                Args::new([conn.clone(), subagent_id.get()])
                    .with(
                        "state",
                        world
                            .get(
                                &world
                                    .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                    .await?,
                                "SUPERSEDED",
                            )
                            .await?,
                    )
                    .with("note", reason.clone())
                    .with("now", at.get()),
            )
            .await?;
            return call(
                world,
                "persistence.sqlite.authority.subagents:AutoResumeClaim",
                Args::default()
                    .with("record", Val::None)
                    .with("superseded", reason.clone()),
            )
            .await;
        }
        world.call(&conn, "execute", Args::new([text("UPDATE resumable_subagents SET state='claimed', owner_pid=?, owner_started_at=?, updated_at=?, record_json=json_set(record_json, '$.auto_attempts', ?, '$.auto_last_at', ?, '$.auto_claim', ?) WHERE subagent_id=? AND state='resumable'"), Val::tuple([owner_pid.get(), owner_started_at.get(), at.get(), op(world, Op::Add, &expected_attempts.get(), &Val::Int(1)).await?, at.get(), parent_sid.get(), subagent_id.get()])])).await?;
        call(
            world,
            "persistence.sqlite.authority.subagents:AutoResumeClaim",
            Args::default()
                .with(
                    "record",
                    call(
                        world,
                        "persistence.sqlite.authority.subagents:_row",
                        Args::new([conn.clone(), subagent_id.get()]),
                    )
                    .await?,
                )
                .with("superseded", Val::None),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.confirm_auto_start`
fn subagent_ledger_verbs_confirm_auto_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.confirm_auto_start.<locals>._do", &[], subagent_ledger_verbs_confirm_auto_start_do, vec![Param { name: "conn", kind: "", default: None }], &[("subagent_id", &subagent_id)]);
        world
            .call(
                &this,
                "_subagent_write",
                Args::new([
                    do_.clone(),
                    world
                        .look_up("persistence.sqlite.authority.subagents:AUTO_RESUME_CANCELLED")
                        .await?,
                ]),
            )
            .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.confirm_auto_start.<locals>._do`
fn subagent_ledger_verbs_confirm_auto_start_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let subagent_id = locals.shared("subagent_id");
        let row = call(
            world,
            "persistence.sqlite.authority.subagents:_row",
            Args::new([conn.clone(), subagent_id.get()]),
        )
        .await?;
        if row.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.authority.subagents:_unstarted_auto_claim",
                        Args::new([row.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return world
                .look_up("persistence.sqlite.authority.subagents:AUTO_RESUME_CANCELLED")
                .await;
        }
        let mut reason = Val::None;
        if world
            .is_true(&{
                reason = call(
                    world,
                    "persistence.sqlite.authority.subagents:_superseded_reason",
                    Args::new([
                        conn.clone(),
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(
                                world,
                                &world.get(&row, "document").await?,
                                &text("auto_claim"),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                reason.clone()
            })
            .await?
        {
            call(
                world,
                "persistence.sqlite.authority.subagents:_note",
                Args::new([conn.clone(), subagent_id.get()])
                    .with(
                        "state",
                        world
                            .get(
                                &world
                                    .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                    .await?,
                                "SUPERSEDED",
                            )
                            .await?,
                    )
                    .with("note", reason.clone())
                    .with("now", call(world, "time:time", Args::default()).await?)
                    .with("from_states", Val::tuple([]))
                    .with("unstarted_claim", Val::Bool(true)),
            )
            .await?;
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("persistence.sqlite.authority.subagents:AUTO_RESUME_CANCELLED")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(": ");
                shown_1 += &shown(world, &reason, ' ', "").await?;
                Val::from(shown_1)
            });
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.settle_auto_refusal`
fn subagent_ledger_verbs_settle_auto_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let claimed_at = locals.shared("claimed_at");
        let kind = locals.shared("kind");
        let attempts = locals.shared("attempts");
        let note = locals.take("note");
        let owner_pid = locals.shared("owner_pid");
        let sql = Shared::of(Val::None);
        let params = Shared::of(Val::None);
        if equal(
            world,
            &kind.get(),
            &world
                .get(
                    &world
                        .look_up("persistence.sqlite.authority.subagents:AutoRefusal")
                        .await?,
                    "CANCELLED",
                )
                .await?,
        )
        .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    text("json_set(record_json, '$.auto_attempts', ?)"),
                    Val::tuple([attempts.get()]),
                ]),
            )
            .await?;
            sql.set(part_1);
            params.set(part_2);
        } else if equal(
            world,
            &kind.get(),
            &world
                .get(
                    &world
                        .look_up("persistence.sqlite.authority.subagents:AutoRefusal")
                        .await?,
                    "TRANSIENT",
                )
                .await?,
        )
        .await?
        {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    text("json_set(record_json, '$.auto_attempts', ?, '$.auto_note', ?)"),
                    Val::tuple([attempts.get(), note.clone()]),
                ]),
            )
            .await?;
            sql.set(part_3);
            params.set(part_4);
        } else {
            let [part_5, part_6] = unpack(
                world,
                &Val::tuple([
                    text("json_set(record_json, '$.auto_off', ?, '$.auto_note', ?)"),
                    Val::tuple([note.clone(), note.clone()]),
                ]),
            )
            .await?;
            sql.set(part_5);
            params.set(part_6);
        }
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.settle_auto_refusal.<locals>._do", &[], subagent_ledger_verbs_settle_auto_refusal_do, vec![Param { name: "conn", kind: "", default: None }], &[("attempts", &attempts), ("claimed_at", &claimed_at), ("kind", &kind), ("owner_pid", &owner_pid), ("params", &params), ("sql", &sql), ("subagent_id", &subagent_id)]);
        world
            .call(&this, "_subagent_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.settle_auto_refusal.<locals>._do`
fn subagent_ledger_verbs_settle_auto_refusal_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attempts = locals.shared("attempts");
        let claimed_at = locals.shared("claimed_at");
        let kind = locals.shared("kind");
        let owner_pid = locals.shared("owner_pid");
        let params = locals.shared("params");
        let sql = locals.shared("sql");
        let subagent_id = locals.shared("subagent_id");
        let row = call(
            world,
            "persistence.sqlite.authority.subagents:_row",
            Args::new([conn.clone(), subagent_id.get()]),
        )
        .await?;
        if row.is_none()
            || (!equal(
                world,
                &world.get(&row, "owner_pid").await?,
                &owner_pid.get(),
            )
            .await?)
            || (!equal(
                world,
                &world
                    .call(
                        &world.get(&row, "document").await?,
                        "get",
                        Args::new([text("auto_last_at")]),
                    )
                    .await?,
                &claimed_at.get(),
            )
            .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority.subagents:_attempts",
                    Args::new([row.clone()]),
                )
                .await?,
                &op(world, Op::Add, &attempts.get(), &Val::Int(1)).await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.authority.subagents:_unstarted_auto_claim",
                    Args::new([row.clone()]),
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
                            let mut shown_1 = String::new();
                            shown_1.push_str(
                                "UPDATE resumable_subagents SET record_json=json_remove(",
                            );
                            shown_1 += &shown(world, &sql.get(), ' ', "").await?;
                            shown_1.push_str(
                                ", '$.auto_claim'), state='resumable' WHERE subagent_id=?",
                            );
                            Val::from(shown_1)
                        },
                        Val::tuple({
                            let mut all_2 = Vec::new();
                            all_2.extend(world.items(&params.get()).await?);
                            all_2.push(subagent_id.get());
                            all_2
                        }),
                    ]),
                )
                .await?;
        } else if (contains(
            world,
            &Val::tuple([
                world
                    .get(
                        &world
                            .look_up("persistence.sqlite.authority.subagents:AutoRefusal")
                            .await?,
                        "CANCELLED",
                    )
                    .await?,
                world
                    .get(
                        &world
                            .look_up("persistence.sqlite.authority.subagents:AutoRefusal")
                            .await?,
                        "TRANSIENT",
                    )
                    .await?,
            ]),
            &kind.get(),
        )
        .await?)
            && (contains(
                world,
                &Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                .await?,
                            "STOPPED",
                        )
                        .await?,
                    world
                        .get(
                            &world
                                .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                .await?,
                            "SUPERSEDED",
                        )
                        .await?,
                ]),
                &world.get(&row, "state").await?,
            )
            .await?)
        {
            call(
                world,
                "persistence.sqlite.authority.subagents:_refund",
                Args::new([conn.clone(), subagent_id.get()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.give_up_auto_resume`
fn subagent_ledger_verbs_give_up_auto_resume(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subagent_id = locals.shared("subagent_id");
        let reason = locals.shared("reason");
        let unit_id = locals.shared("unit_id");
        let completion = locals.shared("completion");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.give_up_auto_resume.<locals>._do", &[], subagent_ledger_verbs_give_up_auto_resume_do, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("completion", &completion), ("reason", &reason), ("subagent_id", &subagent_id), ("unit_id", &unit_id)]);
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &this,
                        "_subagent_write",
                        Args::new([
                            do_.clone(),
                            world
                                .get(
                                    &world
                                        .look_up(
                                            "persistence.sqlite.authority.subagents:GiveUpOutcome",
                                        )
                                        .await?,
                                    "NOT_OWED",
                                )
                                .await?,
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world
                    .look_up("persistence.sqlite.authority.subagents:_RouteMoved")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .get(
                                &world
                                    .look_up("persistence.sqlite.authority.subagents:GiveUpOutcome")
                                    .await?,
                                "ROUTE_MOVED",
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
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.give_up_auto_resume.<locals>._do`
fn subagent_ledger_verbs_give_up_auto_resume_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let completion = locals.shared("completion");
        let reason = locals.shared("reason");
        let subagent_id = locals.shared("subagent_id");
        let unit_id = locals.shared("unit_id");
        if !equal(world, &world.get(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("UPDATE resumable_subagents SET record_json=json_set(record_json, '$.auto_gave_up', ?, '$.auto_off', ?, '$.auto_note', ?), updated_at=? WHERE subagent_id=? AND state IN ('resumable','expired') AND ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:OWED_SQL").await?, ' ', "").await?;
shown_1.push_str(" AND json_extract(record_json, '$.unit_id') IS ?");
Val::from(shown_1) }, Val::tuple([reason.get(), reason.get(), reason.get(), at.get(), subagent_id.get(), unit_id.get()])])).await?, "rowcount").await?, &Val::Int(1)).await? {
return world.get(&world.look_up("persistence.sqlite.authority.subagents:GiveUpOutcome").await?, "NOT_OWED").await;
}
        let got = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT updated_at FROM async_delegations WHERE delegation_id=?"),
                            Val::tuple([unit_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if completion.get().is_none() {
            if !got.is_none() {
                return Err(raised(
                    world,
                    &world
                        .look_up("persistence.sqlite.authority.subagents:_RouteMoved")
                        .await?,
                )
                .await);
            }
            return world
                .get(
                    &world
                        .look_up("persistence.sqlite.authority.subagents:GiveUpOutcome")
                        .await?,
                    "NO_ROUTE",
                )
                .await;
        }
        if got.is_none()
            || (!equal(
                world,
                &item(world, &got, &Val::Int(0)).await?,
                &world.get(&completion.get(), "unit_updated_at").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &world
                    .look_up("persistence.sqlite.authority.subagents:_RouteMoved")
                    .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.authority.subagents:_insert_completion",
            Args::new([conn.clone(), completion.get(), at.get()]),
        )
        .await?;
        world
            .get(
                &world
                    .look_up("persistence.sqlite.authority.subagents:GiveUpOutcome")
                    .await?,
                "RECORDED",
            )
            .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.supersede_subagents_for_session`
fn subagent_ledger_verbs_supersede_subagents_for_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let note = locals.shared("note");
        let session_key = locals.take("session_key");
        let origin_ui_session_id = locals.take("origin_ui_session_id");
        let parent_session_id = locals.take("parent_session_id");
        let promised_only = locals.take("promised_only");
        let selectors = Shared::of(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("origin_session"), session_key.clone()]),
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
            return Ok(Val::Int(0));
        }
        let owed_only = Shared::of(if world.is_true(&promised_only).await? {
            {
                let mut shown_6 = String::new();
                shown_6.push_str(" AND ");
                shown_6 += &shown(
                    world,
                    &world
                        .look_up("persistence.sqlite.authority.subagents:OWED_SQL")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_6)
            }
        } else {
            text("")
        });
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.supersede_subagents_for_session.<locals>._do", &[], subagent_ledger_verbs_supersede_subagents_for_session_do, vec![Param { name: "conn", kind: "", default: None }], &[("note", &note), ("owed_only", &owed_only), ("selectors", &selectors)]);
        call(
            world,
            "builtins:int",
            Args::new([{
                let first_7 = world
                    .call(
                        &this,
                        "_subagent_write",
                        Args::new([do_.clone(), Val::Int(0)]),
                    )
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.supersede_subagents_for_session.<locals>._do`
fn subagent_ledger_verbs_supersede_subagents_for_session_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let note = locals.shared("note");
        let owed_only = locals.shared("owed_only");
        let selectors = locals.shared("selectors");
        let now = call(world, "time:time", Args::default()).await?;
        let where_ = world
            .call(
                &text(" OR "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &selectors.get()).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let col = part_4;
                        let _unused = part_5;
                        all_1.push({
                            let mut shown_6 = String::new();
                            shown_6 += &shown(world, &col, ' ', "").await?;
                            shown_6.push_str("=?");
                            Val::from(shown_6)
                        });
                    }
                    all_1
                })]),
            )
            .await?;
        let matching = {
            let mut shown_7 = String::new();
            shown_7.push_str("SELECT delegation_id FROM async_delegations WHERE ");
            shown_7 += &shown(world, &where_, ' ', "").await?;
            Val::from(shown_7)
        };
        let values = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &selectors.get()).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let _unused = part_11;
                let val = part_12;
                all_8.push(val.clone());
            }
            all_8
        });
        world.call(&conn, "execute", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("UPDATE async_delegations SET delivery_state='dropped' WHERE state='running' AND (");
shown_13 += &shown(world, &where_, ' ', "").await?;
shown_13.push_str(") AND delivery_state!='dropped' AND delegation_id IN (SELECT json_extract(record_json, '$.unit_id') FROM resumable_subagents)");
Val::from(shown_13) }, values.clone()])).await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("UPDATE resumable_subagents SET record_json=json_set(record_json, ");
shown_14 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:_SET_CANCEL").await?, ' ', "").await?;
shown_14.push_str(") WHERE state='running' AND json_extract(record_json, '$.auto_cancel') IS NULL AND json_extract(record_json, '$.unit_id') IN (");
shown_14 += &shown(world, &matching, ' ', "").await?;
shown_14.push_str(")");
Val::from(shown_14) }, Val::tuple({ let mut all_15 = Vec::new();
all_15.push(world.get(&world.look_up("persistence.sqlite.authority.subagents:SubagentState").await?, "SUPERSEDED.value").await?);
all_15.push(note.get());
all_15.extend(world.items(&values).await?);
all_15 })])).await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_16 = String::new();
shown_16.push_str("SELECT subagent_id FROM resumable_subagents WHERE (state='claimed' OR (state='resumable'");
shown_16 += &shown(world, &owed_only.get(), ' ', "").await?;
shown_16.push_str(") OR (state='expired' AND ");
shown_16 += &shown(world, &world.look_up("persistence.sqlite.authority.subagents:OWED_SQL").await?, ' ', "").await?;
shown_16.push_str(")) AND json_extract(record_json, '$.unit_id') IN (");
shown_16 += &shown(world, &matching, ' ', "").await?;
shown_16.push_str(")");
Val::from(shown_16) }, values.clone()])).await?, "fetchall", Args::default()).await?;
        call(world, "builtins:sum", Args::new([list({ let mut all_17 = Vec::new();
let mut each_18 = Each::of(world, &rows).await?;
while let Some(thing_19) = each_18.next(world).await? {
let [part_20] = unpack(world, &thing_19).await?;
let sid = part_20;
all_17.push({ let first_22 = call(world, "persistence.sqlite.authority.subagents:_note", Args::new([conn.clone(), sid.clone()]).with("state", world.get(&world.look_up("persistence.sqlite.authority.subagents:SubagentState").await?, "SUPERSEDED").await?).with("note", note.get()).with("now", now.clone()).with("unstarted_claim", Val::Bool(true))).await?;
if world.is_true(&first_22).await? { first_22 } else { { let first_21 = call(world, "persistence.sqlite.authority.subagents:_cancel_expired", Args::new([conn.clone(), sid.clone(), note.get(), now.clone()])).await?;
if world.is_true(&first_21).await? { first_21 } else { call(world, "persistence.sqlite.authority.subagents:_cancel_manual_claim", Args::new([conn.clone(), sid.clone()]).with("state", world.get(&world.look_up("persistence.sqlite.authority.subagents:SubagentState").await?, "SUPERSEDED").await?).with("note", note.get()).with("now", now.clone())).await? } } } });
}
all_17 })])).await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.dismiss_subagent`
fn subagent_ledger_verbs_dismiss_subagent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let expected = locals.shared("expected");
        let note = locals.shared("note");
        let now = locals.take("now");
        let at = Shared::of(
            call(
                world,
                "persistence.sqlite.authority.subagents:_at",
                Args::new([now.clone()]),
            )
            .await?,
        );
        let sid = Shared::of(world.get(&expected.get(), "subagent_id").await?);
        let do_ = world.closure("persistence.sqlite.authority.subagents:SubagentLedgerVerbs.dismiss_subagent.<locals>._do", &[], subagent_ledger_verbs_dismiss_subagent_do, vec![Param { name: "conn", kind: "", default: None }], &[("at", &at), ("expected", &expected), ("note", &note), ("sid", &sid)]);
        world
            .call(&this, "_subagent_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority.subagents:SubagentLedgerVerbs.dismiss_subagent.<locals>._do`
fn subagent_ledger_verbs_dismiss_subagent_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let at = locals.shared("at");
        let expected = locals.shared("expected");
        let note = locals.shared("note");
        let sid = locals.shared("sid");
        let record = call(
            world,
            "persistence.sqlite.authority.subagents:_row",
            Args::new([conn.clone(), sid.get()]),
        )
        .await?;
        if record.is_none() || (!equal(world, &record, &expected.get()).await?) {
            return Ok(Val::None);
        }
        if (equal(
            world,
            &world.get(&record, "state").await?,
            &world
                .get(
                    &world
                        .look_up("persistence.sqlite.authority.subagents:SubagentState")
                        .await?,
                    "CLAIMED",
                )
                .await?,
        )
        .await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&record, "document").await?,
                            "get",
                            Args::new([text("auto_claim")]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(if world.is_true(&call(world, "persistence.sqlite.authority.subagents:_cancel_manual_claim", Args::new([conn.clone(), sid.get()]).with("state", world.get(&world.look_up("persistence.sqlite.authority.subagents:SubagentState").await?, "STOPPED").await?).with("note", note.get()).with("now", at.get())).await?).await? { text("recorded") } else { Val::None });
        }
        let done = {
            let first_1 = call(
                world,
                "persistence.sqlite.authority.subagents:_note",
                Args::new([conn.clone(), sid.get()])
                    .with(
                        "state",
                        world
                            .get(
                                &world
                                    .look_up("persistence.sqlite.authority.subagents:SubagentState")
                                    .await?,
                                "STOPPED",
                            )
                            .await?,
                    )
                    .with("note", note.get())
                    .with("now", at.get())
                    .with(
                        "from_states",
                        Val::tuple([
                            world
                                .get(
                                    &world
                                        .look_up(
                                            "persistence.sqlite.authority.subagents:SubagentState",
                                        )
                                        .await?,
                                    "RESUMABLE",
                                )
                                .await?,
                            world
                                .get(
                                    &world
                                        .look_up(
                                            "persistence.sqlite.authority.subagents:SubagentState",
                                        )
                                        .await?,
                                    "SUPERSEDED",
                                )
                                .await?,
                        ]),
                    )
                    .with("unpin", Val::Bool(true))
                    .with("unstarted_claim", Val::Bool(true)),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite.authority.subagents:_cancel_expired",
                    Args::new([conn.clone(), sid.get(), note.get(), at.get()]),
                )
                .await?
            }
        };
        Ok(if world.is_true(&done).await? {
            text("dismissed")
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.authority.subagents:_record", record),
    code!("persistence.sqlite.authority.subagents:_row", row),
    code!("persistence.sqlite.authority.subagents:_rows", rows),
    code!("persistence.sqlite.authority.subagents:_upsert", upsert),
    code!(
        "persistence.sqlite.authority.subagents:_apply_limits",
        apply_limits
    ),
    code!("persistence.sqlite.authority.subagents:_note", note),
    code!(
        "persistence.sqlite.authority.subagents:_cancel_expired",
        cancel_expired
    ),
    code!(
        "persistence.sqlite.authority.subagents:_cancel_manual_claim",
        cancel_manual_claim
    ),
    code!(
        "persistence.sqlite.authority.subagents:_superseded_reason",
        superseded_reason
    ),
    code!(
        "persistence.sqlite.authority.subagents:_superseded_reason.<locals>.step",
        superseded_reason_step
    ),
    code!(
        "persistence.sqlite.authority.subagents:_unstarted_auto_claim",
        unstarted_auto_claim
    ),
    code!("persistence.sqlite.authority.subagents:_attempts", attempts),
    code!("persistence.sqlite.authority.subagents:_refund", refund),
    code!(
        "persistence.sqlite.authority.subagents:_insert_completion",
        insert_completion
    ),
    code!(
        "persistence.sqlite.authority.subagents:recover_subagents",
        recover_subagents
    ),
    code!("persistence.sqlite.authority.subagents:_at", at),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs._ledger_write",
        subagent_ledger_verbs_ledger_write
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs._ledger_read",
        subagent_ledger_verbs_ledger_read
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs._subagent_write",
        subagent_ledger_verbs_subagent_write
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs._subagent_read",
        subagent_ledger_verbs_subagent_read
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_subagent",
        subagent_ledger_verbs_get_subagent
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_subagent.<locals>.<lambda>",
        subagent_ledger_verbs_get_subagent_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_inflight_subagents",
        subagent_ledger_verbs_list_inflight_subagents
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_inflight_subagents.<locals>.<lambda>",
        subagent_ledger_verbs_list_inflight_subagents_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_continuable_subagents",
        subagent_ledger_verbs_list_continuable_subagents
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_continuable_subagents.<locals>.<lambda>",
        subagent_ledger_verbs_list_continuable_subagents_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_pinned_subagents",
        subagent_ledger_verbs_list_pinned_subagents
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_auto_resume_candidates",
        subagent_ledger_verbs_list_auto_resume_candidates
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_auto_resume_candidates.<locals>.<lambda>",
        subagent_ledger_verbs_list_auto_resume_candidates_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.has_owed_subagents",
        subagent_ledger_verbs_has_owed_subagents
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_waiting_subagents",
        subagent_ledger_verbs_list_waiting_subagents
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.list_waiting_subagents.<locals>.<lambda>",
        subagent_ledger_verbs_list_waiting_subagents_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.subagent_parent_superseded",
        subagent_ledger_verbs_subagent_parent_superseded
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.subagent_parent_superseded.<locals>.<lambda>",
        subagent_ledger_verbs_subagent_parent_superseded_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_delegation_route",
        subagent_ledger_verbs_get_delegation_route
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.get_delegation_route.<locals>.read",
        subagent_ledger_verbs_get_delegation_route_read
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.put_subagent",
        subagent_ledger_verbs_put_subagent
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.put_subagent.<locals>._do",
        subagent_ledger_verbs_put_subagent_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.start_auto_resumed_run",
        subagent_ledger_verbs_start_auto_resumed_run
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.start_auto_resumed_run.<locals>._do",
        subagent_ledger_verbs_start_auto_resumed_run_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.checkpoint_subagent",
        subagent_ledger_verbs_checkpoint_subagent
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.checkpoint_subagent.<locals>._do",
        subagent_ledger_verbs_checkpoint_subagent_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.mark_subagents_gateway_shutdown",
        subagent_ledger_verbs_mark_subagents_gateway_shutdown
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.mark_subagents_gateway_shutdown.<locals>.<lambda>",
        subagent_ledger_verbs_mark_subagents_gateway_shutdown_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.apply_subagent_limits",
        subagent_ledger_verbs_apply_subagent_limits
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.apply_subagent_limits.<locals>._do",
        subagent_ledger_verbs_apply_subagent_limits_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_subagent",
        subagent_ledger_verbs_claim_subagent
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_subagent.<locals>.<lambda>",
        subagent_ledger_verbs_claim_subagent_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.hand_back_subagent",
        subagent_ledger_verbs_hand_back_subagent
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.hand_back_subagent.<locals>._do",
        subagent_ledger_verbs_hand_back_subagent_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.note_subagent",
        subagent_ledger_verbs_note_subagent
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.note_subagent.<locals>.<lambda>",
        subagent_ledger_verbs_note_subagent_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_expired_subagent",
        subagent_ledger_verbs_cancel_expired_subagent
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_expired_subagent.<locals>.<lambda>",
        subagent_ledger_verbs_cancel_expired_subagent_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_manual_subagent_claim",
        subagent_ledger_verbs_cancel_manual_subagent_claim
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.cancel_manual_subagent_claim.<locals>.<lambda>",
        subagent_ledger_verbs_cancel_manual_subagent_claim_lambda
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_auto_resume",
        subagent_ledger_verbs_claim_auto_resume
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.claim_auto_resume.<locals>._do",
        subagent_ledger_verbs_claim_auto_resume_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.confirm_auto_start",
        subagent_ledger_verbs_confirm_auto_start
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.confirm_auto_start.<locals>._do",
        subagent_ledger_verbs_confirm_auto_start_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.settle_auto_refusal",
        subagent_ledger_verbs_settle_auto_refusal
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.settle_auto_refusal.<locals>._do",
        subagent_ledger_verbs_settle_auto_refusal_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.give_up_auto_resume",
        subagent_ledger_verbs_give_up_auto_resume
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.give_up_auto_resume.<locals>._do",
        subagent_ledger_verbs_give_up_auto_resume_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.supersede_subagents_for_session",
        subagent_ledger_verbs_supersede_subagents_for_session
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.supersede_subagents_for_session.<locals>._do",
        subagent_ledger_verbs_supersede_subagents_for_session_do
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.dismiss_subagent",
        subagent_ledger_verbs_dismiss_subagent
    ),
    code!(
        "persistence.sqlite.authority.subagents:SubagentLedgerVerbs.dismiss_subagent.<locals>._do",
        subagent_ledger_verbs_dismiss_subagent_do
    ),
];
