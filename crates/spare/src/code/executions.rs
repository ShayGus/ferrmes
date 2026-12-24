//! `cron.executions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.executions:_owner_is_live`
fn owner_is_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let started_at = locals.take("started_at");
        let mut done_1 = block(async {
            let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
            if !(world
                .is_true(
                    &world
                        .call(&pid_exists, "__call__", Args::new([pid.clone()]))
                        .await?,
                )
                .await?)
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
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if started_at.is_none() {
            return Ok(Val::Bool(
                equal(
                    world,
                    &pid,
                    &call(world, "os:getpid", Args::default()).await?,
                )
                .await?,
            ));
        }
        let current = call(
            world,
            "cron.executions:_process_start_time",
            Args::new([pid.clone()]),
        )
        .await?;
        if current.is_none() {
            return Ok(Val::Bool(true));
        }
        let start_time_fingerprints_match = world
            .look_up("gateway.status:start_time_fingerprints_match")
            .await?;
        world
            .call(
                &start_time_fingerprints_match,
                "__call__",
                Args::new([started_at.clone(), current.clone()]),
            )
            .await
    })
}

/// `cron.executions:create_execution`
fn create_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let source = locals.take("source");
        let scheduled_instant = locals.take("scheduled_instant");
        let canonical_instant = world.look_up("cron.occurrences:scheduled_instant").await?;
        let now = world
            .call(
                &call(world, "cron.executions:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let execution_id = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        let pid = call(world, "os:getpid", Args::default()).await?;
        let mut record = Val::None;
        let scope_1 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
world.call(&conn, "execute", Args::new([text("INSERT INTO executions\n               (id, job_id, source, process_id, pid, process_started_at,\n                status, claimed_at, scheduled_instant)\n               VALUES (?, ?, ?, ?, ?, ?, 'claimed', ?, ?)"), Val::tuple([execution_id.clone(), call(world, "builtins:str", Args::new([job_id.clone()])).await?, call(world, "builtins:str", Args::new([source.clone()])).await?, world.look_up("cron.executions:_PROCESS_ID").await?, pid.clone(), call(world, "cron.executions:_process_start_time", Args::new([pid.clone()])).await?, now.clone(), world.call(&canonical_instant, "__call__", Args::new([scheduled_instant.clone()])).await?])])).await?;
record = call(world, "cron.executions:_fetch", Args::new([conn.clone(), execution_id.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !!record.is_none() {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        call(
            world,
            "cron.executions:_emit_execution_state",
            Args::new([record.clone()]),
        )
        .await?;
        Ok(record.clone())
    })
}

/// `cron.executions:set_execution_occurrence`
fn set_execution_occurrence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let instant = locals.take("instant");
        let scheduled_instant = world.look_up("cron.occurrences:scheduled_instant").await?;
        let scope_1 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let cur = world.call(&conn, "execute", Args::new([text("UPDATE executions SET scheduled_instant=? WHERE id=? AND status='claimed' AND handoff_pending=0 AND process_id=? AND pid=?"), Val::tuple([world.call(&scheduled_instant, "__call__", Args::new([instant.clone()])).await?, execution_id.clone(), world.look_up("cron.executions:_PROCESS_ID").await?, call(world, "os:getpid", Args::default()).await?])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("Cron occurrence could not be bound before dispatch")])).await?).await);
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.executions:mark_execution_handoff_pending`
fn mark_execution_handoff_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let mut record = Val::None;
        let scope_1 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let cur = world.call(&conn, "execute", Args::new([text("UPDATE executions\n               SET handoff_pending=1, handoff_started_at=?\n               WHERE id=? AND status='claimed'\n                 AND process_id=? AND pid=?"), Val::tuple([call(world, "time:time", Args::default()).await?, execution_id.clone(), world.look_up("cron.executions:_PROCESS_ID").await?, call(world, "os:getpid", Args::default()).await?])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::None));
}
record = call(world, "cron.executions:_fetch", Args::new([conn.clone(), execution_id.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "cron.executions:_emit_execution_state",
            Args::new([record.clone()]),
        )
        .await?;
        Ok(record.clone())
    })
}

/// `cron.executions:adopt_claimed_execution`
fn adopt_claimed_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let pid = call(world, "os:getpid", Args::default()).await?;
        let process_started_at = call(
            world,
            "cron.executions:_process_start_time",
            Args::new([pid.clone()]),
        )
        .await?;
        let now = world
            .call(
                &call(world, "cron.executions:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let mut record = Val::None;
        let scope_1 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let cur = world.call(&conn, "execute", Args::new([text("UPDATE executions\n               SET process_id=?, pid=?, process_started_at=?,\n                   status='running', started_at=?, handoff_pending=0,\n                   handoff_started_at=NULL\n               WHERE id=? AND status='claimed' AND handoff_pending=1"), Val::tuple([world.look_up("cron.executions:_PROCESS_ID").await?, pid.clone(), process_started_at.clone(), now.clone(), execution_id.clone()])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::None));
}
record = call(world, "cron.executions:_fetch", Args::new([conn.clone(), execution_id.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "cron.executions:_emit_execution_state",
            Args::new([record.clone()]),
        )
        .await?;
        Ok(record.clone())
    })
}

/// `cron.executions:record_missed_occurrences`
fn record_missed_occurrences(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let count = locals.take("count");
        let first_instant = locals.take("first_instant");
        let detail = locals.take("detail");
        let canonical_instant = world.look_up("cron.occurrences:scheduled_instant").await?;
        if ordered(world, &count, &Val::Int(1), std::cmp::Ordering::is_lt).await? {
            return Ok(Val::None);
        }
        let now = world
            .call(
                &call(world, "cron.executions:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let execution_id = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        let pid = call(world, "os:getpid", Args::default()).await?;
        let mut record = Val::None;
        let scope_1 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
world.call(&conn, "execute", Args::new([text("INSERT INTO executions\n               (id, job_id, source, process_id, pid, process_started_at,\n                status, claimed_at, finished_at, error, scheduled_instant)\n               VALUES (?, ?, 'scheduler', ?, ?, ?, 'missed', ?, ?, ?, ?)"), Val::tuple([execution_id.clone(), call(world, "builtins:str", Args::new([job_id.clone()])).await?, world.look_up("cron.executions:_PROCESS_ID").await?, pid.clone(), call(world, "cron.executions:_process_start_time", Args::new([pid.clone()])).await?, now.clone(), now.clone(), { let mut shown_4 = String::new();
shown_4.push_str("missed ×");
shown_4 += &shown(world, &count, ' ', "").await?;
shown_4.push_str(" (");
shown_4 += &shown(world, &detail, ' ', "").await?;
shown_4.push_str(")");
Val::from(shown_4) }, world.call(&canonical_instant, "__call__", Args::new([first_instant.clone()])).await?])])).await?;
call(world, "cron.executions:_prune_unlocked", Args::new([conn.clone()])).await?;
record = call(world, "cron.executions:_fetch", Args::new([conn.clone(), execution_id.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "cron.executions:_emit_execution_state",
            Args::new([record.clone()]),
        )
        .await?;
        Ok(record.clone())
    })
}

/// `cron.executions:recover_receipted_execution`
fn recover_receipted_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let job_id = locals.take("job_id");
        let success = locals.take("success");
        let error = locals.take("error");
        let delivery_outcome = locals.take("delivery_outcome");
        let sanitize_persisted_error = world
            .look_up("cron.jobs_error_text:sanitize_persisted_error")
            .await?;
        let now = world
            .call(
                &call(world, "cron.executions:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let detail = if world.is_true(&success).await? {
            Val::None
        } else {
            world
                .call(
                    &sanitize_persisted_error,
                    "__call__",
                    Args::new([if world.is_true(&error).await? {
                        call(world, "builtins:str", Args::new([error.clone()])).await?
                    } else {
                        text("unknown failure")
                    }]),
                )
                .await?
        };
        let mut record = Val::None;
        let scope_1 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let row = call(world, "cron.executions:_recoverable_row", Args::new([conn.clone(), execution_id.clone(), job_id.clone()])).await?;
if row.is_none() || world.is_true(&call(world, "cron.executions:_row_owner_live", Args::new([row.clone()])).await?).await? {
return Ok(Flow::Return(Val::None));
}
world.call(&conn, "execute", Args::new([text("UPDATE executions SET status=?, finished_at=?, error=?, handoff_pending=0,\n               handoff_started_at=NULL, delivery_outcome=? WHERE id=?"), Val::tuple([if world.is_true(&success).await? { text("completed") } else { text("failed") }, now.clone(), detail.clone(), delivery_outcome.clone(), execution_id.clone()])])).await?;
call(world, "cron.executions:_prune_unlocked", Args::new([conn.clone()])).await?;
record = call(world, "cron.executions:_fetch", Args::new([conn.clone(), execution_id.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "cron.executions:_emit_execution_state",
            Args::new([record.clone()]).with("delivery_outcome", delivery_outcome.clone()),
        )
        .await?;
        call(
            world,
            "cron.executions:record_cron_finish",
            Args::new([record.clone(), delivery_outcome.clone()]),
        )
        .await?;
        Ok(record.clone())
    })
}

/// `cron.executions:recover_interrupted_executions`
fn recover_interrupted_executions(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = world
            .call(
                &call(world, "cron.executions:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let mut changed = Val::Int(0);
        let recovered = list(vec![]);
        let mut stale_after = Val::None;
        let mut stale_after_resolved = Val::Bool(false);
        let mut record = Val::None;
        let scope_1 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, status, process_id, pid, process_started_at,\n                      handoff_pending, handoff_started_at, claimed_at, progress_at\n               FROM executions\n               WHERE status IN ('claimed','running')")])).await?, "fetchall", Args::default()).await?;
let mut each_4 = Each::of(world, &rows).await?;
while let Some(thing_5) = each_4.next(world).await? {
let row = thing_5;
if equal(world, &item(world, &row, &text("process_id")).await?, &world.look_up("cron.executions:_PROCESS_ID").await?).await? {
continue;
}
let mut reason = world.look_up("cron.executions:_OWNER_GONE_REASON").await?;
if world.is_true(&call(world, "cron.executions:_owner_is_live", Args::new([call(world, "builtins:int", Args::new([item(world, &row, &text("pid")).await?])).await?, item(world, &row, &text("process_started_at")).await?])).await?).await? {
if !world.is_true(&stale_after_resolved).await? {
stale_after = call(world, "cron.executions:_live_owner_stale_after_seconds", Args::default()).await?;
stale_after_resolved = Val::Bool(true);
}
if stale_after.is_none() || (ordered(world, &call(world, "cron.executions:_stale_age_seconds", Args::new([item(world, &row, &text("claimed_at")).await?, item(world, &row, &text("progress_at")).await?])).await?, &stale_after, std::cmp::Ordering::is_le).await?) {
continue;
}
reason = world.look_up("cron.executions:_OWNER_WEDGED_REASON").await?;
}
let handoff_started_at = item(world, &row, &text("handoff_started_at")).await?;
if world.is_true(&item(world, &row, &text("handoff_pending")).await?).await? && !handoff_started_at.is_none() && (ordered(world, &op(world, Op::Sub, &call(world, "time:time", Args::default()).await?, &call(world, "builtins:float", Args::new([handoff_started_at.clone()])).await?).await?, &world.look_up("cron.executions:HANDOFF_ADOPTION_GRACE_SECONDS").await?, std::cmp::Ordering::is_lt).await?) {
continue;
}
let cur = world.call(&conn, "execute", Args::new([text("UPDATE executions\n                   SET status='unknown', finished_at=?, error=?,\n                       handoff_pending=0, handoff_started_at=NULL\n                   WHERE id=? AND status=? AND process_id=? AND pid=?\n                     AND handoff_pending=?\n                     AND handoff_started_at IS ?\n                     AND claimed_at=? AND progress_at IS ?"), Val::tuple([now.clone(), reason.clone(), item(world, &row, &text("id")).await?, item(world, &row, &text("status")).await?, item(world, &row, &text("process_id")).await?, item(world, &row, &text("pid")).await?, item(world, &row, &text("handoff_pending")).await?, item(world, &row, &text("handoff_started_at")).await?, item(world, &row, &text("claimed_at")).await?, item(world, &row, &text("progress_at")).await?])])).await?;
changed = change(world, Op::Add, &changed, &world.get(&cur, "rowcount").await?).await?;
if world.is_true(&world.get(&cur, "rowcount").await?).await? {
record = call(world, "cron.executions:_fetch", Args::new([conn.clone(), item(world, &row, &text("id")).await?])).await?;
if !record.is_none() {
world.call(&recovered, "append", Args::new([record.clone()])).await?;
}
}
}
if world.is_true(&changed).await? {
call(world, "cron.executions:_prune_unlocked", Args::new([conn.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_6 = Each::of(world, &recovered).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            record = thing_7;
            call(
                world,
                "cron.executions:_emit_execution_state",
                Args::new([record.clone()]),
            )
            .await?;
        }
        Ok(changed.clone())
    })
}

/// `cron.executions:terminalize_dead_owner`
fn terminalize_dead_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let reason = locals.take("reason");
        let now = world
            .call(
                &call(world, "cron.executions:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let mut record = Val::None;
        let scope_1 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, status, process_id, pid, process_started_at,\n                      handoff_pending, handoff_started_at\n               FROM executions WHERE id=?"), Val::tuple([execution_id.clone()])])).await?, "fetchone", Args::default()).await?;
if row.is_none() || (!contains(world, &Val::tuple([text("claimed"), text("running")]), &item(world, &row, &text("status")).await?).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
if equal(world, &item(world, &row, &text("process_id")).await?, &world.look_up("cron.executions:_PROCESS_ID").await?).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
if world.is_true(&call(world, "cron.executions:_owner_is_live", Args::new([call(world, "builtins:int", Args::new([item(world, &row, &text("pid")).await?])).await?, item(world, &row, &text("process_started_at")).await?])).await?).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
let handoff_started_at = item(world, &row, &text("handoff_started_at")).await?;
if world.is_true(&item(world, &row, &text("handoff_pending")).await?).await? && !handoff_started_at.is_none() && (ordered(world, &op(world, Op::Sub, &call(world, "time:time", Args::default()).await?, &call(world, "builtins:float", Args::new([handoff_started_at.clone()])).await?).await?, &world.look_up("cron.executions:HANDOFF_ADOPTION_GRACE_SECONDS").await?, std::cmp::Ordering::is_lt).await?) {
return Ok(Flow::Return(Val::Bool(false)));
}
let cur = world.call(&conn, "execute", Args::new([text("UPDATE executions\n               SET status='unknown', finished_at=?, error=?,\n                   handoff_pending=0, handoff_started_at=NULL\n               WHERE id=? AND status=? AND process_id=? AND pid=?"), Val::tuple([now.clone(), reason.clone(), item(world, &row, &text("id")).await?, item(world, &row, &text("status")).await?, item(world, &row, &text("process_id")).await?, item(world, &row, &text("pid")).await?])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
record = call(world, "cron.executions:_fetch", Args::new([conn.clone(), execution_id.clone()])).await?;
call(world, "cron.executions:_prune_unlocked", Args::new([conn.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "cron.executions:_emit_execution_state",
            Args::new([record.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.executions:give_up_execution`
fn give_up_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let reason = locals.take("reason");
        let now = world
            .call(
                &call(world, "cron.executions:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let mut record = Val::None;
        let scope_1 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let cur = world.call(&conn, "execute", Args::new([text("UPDATE executions SET status='unknown', finished_at=?, error=?,\n                   handoff_pending=0, handoff_started_at=NULL\n               WHERE id=? AND status IN ('claimed','running') AND process_id=? AND pid=?"), Val::tuple([now.clone(), reason.clone(), call(world, "builtins:str", Args::new([execution_id.clone()])).await?, world.look_up("cron.executions:_PROCESS_ID").await?, call(world, "os:getpid", Args::default()).await?])])).await?;
if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
record = call(world, "cron.executions:_fetch", Args::new([conn.clone(), call(world, "builtins:str", Args::new([execution_id.clone()])).await?])).await?;
call(world, "cron.executions:_prune_unlocked", Args::new([conn.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "cron.executions:_emit_execution_state",
            Args::new([record.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.executions:latest_execution`
fn latest_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let rows = call(
            world,
            "cron.executions:list_executions",
            Args::default()
                .with("job_id", job_id.clone())
                .with("limit", Val::Int(1)),
        )
        .await?;
        Ok(if world.is_true(&rows).await? {
            item(world, &rows, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `cron.executions:cancellable_execution`
fn cancellable_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        world
            .call(
                &call(
                    world,
                    "cron.executions:live_executions",
                    Args::new([list(vec![job_id.clone()])]),
                )
                .await?,
                "get",
                Args::new([call(world, "builtins:str", Args::new([job_id.clone()])).await?]),
            )
            .await
    })
}

/// `cron.executions:live_executions`
fn live_executions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_ids = locals.take("job_ids");
        let clean = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([job_ids.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let job_id = thing_3;
                if !world.is_true(&job_id).await? {
                    continue;
                }
                all_1.push(call(world, "builtins:str", Args::new([job_id.clone()])).await?);
            }
            all_1
        });
        if !world.is_true(&clean).await? {
            return Ok(NewDict::default().done());
        }
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &clean).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let _unused = thing_6;
                        all_4.push(text("?"));
                    }
                    all_4
                })]),
            )
            .await?;
        let mut rows = Val::None;
        let scope_7 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_9 = enter(world, &scope_7).await?;
        let done_8 = block(async {
let conn = entered_9;
rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT * FROM executions WHERE job_id IN (");
shown_10 += &shown(world, &placeholders, ' ', "").await?;
shown_10.push_str(") AND status IN ('claimed', 'running')\n               ORDER BY julianday(claimed_at) DESC, claimed_at DESC, id DESC");
Val::from(shown_10) }, clean.clone()])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let live = NewDict::default().done();
        let mut each_11 = Each::of(world, &rows).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let row = thing_12;
            if (!contains(world, &live, &item(world, &row, &text("job_id")).await?).await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "cron.executions:_row_owner_live",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                let new_13 = call(world, "builtins:dict", Args::new([row.clone()])).await?;
                put_item(
                    world,
                    &live,
                    &item(world, &row, &text("job_id")).await?,
                    new_13,
                )
                .await?;
            }
        }
        Ok(live.clone())
    })
}

/// `cron.executions:latest_executions`
fn latest_executions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_ids = locals.take("job_ids");
        let clean = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([job_ids.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let job_id = thing_3;
                if !world.is_true(&job_id).await? {
                    continue;
                }
                all_1.push(call(world, "builtins:str", Args::new([job_id.clone()])).await?);
            }
            all_1
        });
        if !world.is_true(&clean).await? {
            return Ok(NewDict::default().done());
        }
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &clean).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let _unused = thing_6;
                        all_4.push(text("?"));
                    }
                    all_4
                })]),
            )
            .await?;
        let mut rows = Val::None;
        let scope_7 = call(world, "cron.executions:_transaction", Args::default()).await?;
        let entered_9 = enter(world, &scope_7).await?;
        let done_8 = block(async {
let conn = entered_9;
rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT e.* FROM executions e WHERE e.id IN (\n                  SELECT id FROM (\n                    SELECT id, ROW_NUMBER() OVER (\n                             PARTITION BY job_id\n                             ORDER BY julianday(claimed_at) DESC, claimed_at DESC, id DESC\n                           ) AS rn\n                    FROM executions WHERE job_id IN (");
shown_10 += &shown(world, &placeholders, ' ', "").await?;
shown_10.push_str("))\n                  WHERE rn=1)");
Val::from(shown_10) }, clean.clone()])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_11 = NewDict::default();
            let mut each_12 = Each::of(world, &rows).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let row = thing_13;
                new_11.put(
                    item(world, &row, &text("job_id")).await?,
                    call(world, "builtins:dict", Args::new([row.clone()])).await?,
                );
            }
            new_11.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.executions:_owner_is_live", owner_is_live),
    code!("cron.executions:create_execution", create_execution),
    code!(
        "cron.executions:set_execution_occurrence",
        set_execution_occurrence
    ),
    code!(
        "cron.executions:mark_execution_handoff_pending",
        mark_execution_handoff_pending
    ),
    code!(
        "cron.executions:adopt_claimed_execution",
        adopt_claimed_execution
    ),
    code!(
        "cron.executions:record_missed_occurrences",
        record_missed_occurrences
    ),
    code!(
        "cron.executions:recover_receipted_execution",
        recover_receipted_execution
    ),
    code!(
        "cron.executions:recover_interrupted_executions",
        recover_interrupted_executions
    ),
    code!(
        "cron.executions:terminalize_dead_owner",
        terminalize_dead_owner
    ),
    code!("cron.executions:give_up_execution", give_up_execution),
    code!("cron.executions:latest_execution", latest_execution),
    code!(
        "cron.executions:cancellable_execution",
        cancellable_execution
    ),
    code!("cron.executions:live_executions", live_executions),
    code!("cron.executions:latest_executions", latest_executions),
];
