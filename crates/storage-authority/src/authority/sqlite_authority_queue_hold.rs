//! `persistence.sqlite.authority._queue_hold` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._queue_hold:held_requests`
fn held_requests(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._queue_hold:QUEUE_HOLD_PREFIX").await?, &session_id).await?])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return call(world, "builtins:frozenset", Args::default()).await;
        }
        let mut held = Val::None;
        let mut done_1 = block(async {
            held = call(
                world,
                "json:loads",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    held = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if !(world
            .is_instance(&held, &world.name("builtins:list")?)
            .await?)
            || !({
                let mut found_3 = true;
                let mut each_5 = Each::of(world, &held).await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let value = thing_6;
                    if !(world
                        .is_instance(&value, &world.name("builtins:str")?)
                        .await?)
                    {
                        found_3 = false;
                        break 'search_4;
                    }
                }
                found_3
            })
        {
            world.call(&world.look_up("persistence.sqlite.authority._queue_hold:logger").await?, "warning", Args::new([text("Session %s: its stored queue hold is unreadable (%.80r); the queue runs as not held. Stop the session again to hold it."), session_id.clone(), item(world, &row, &Val::Int(0)).await?])).await?;
            return call(world, "builtins:frozenset", Args::default()).await;
        }
        call(world, "builtins:frozenset", Args::new([held.clone()])).await
    })
}

/// `persistence.sqlite.authority._queue_hold:add_held`
fn add_held(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let request_ids = locals.take("request_ids");
        let held = call(
            world,
            "persistence.sqlite.authority._queue_hold:held_requests",
            Args::new([conn.clone(), session_id.clone()]),
        )
        .await?;
        let merged = op(
            world,
            Op::Or,
            &held,
            &call(
                world,
                "builtins:frozenset",
                Args::new([request_ids.clone()]),
            )
            .await?,
        )
        .await?;
        if !equal(world, &merged, &held).await? {
            world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._queue_hold:QUEUE_HOLD_PREFIX").await?, &session_id).await?, call(world, "json:dumps", Args::new([call(world, "builtins:sorted", Args::new([merged.clone()])).await?])).await?])])).await?;
        }
        Ok(merged.clone())
    })
}

/// `persistence.sqlite.authority._queue_hold:release_hold`
fn release_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        Ok(Val::Bool(ordered(world, &world.get(&world.call(&conn, "execute", Args::new([text("DELETE FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.authority._queue_hold:QUEUE_HOLD_PREFIX").await?, &session_id).await?])])).await?, "rowcount").await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?))
    })
}

/// `persistence.sqlite.authority._queue_hold:inherit_hold`
fn inherit_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let replaced_admission_id = locals.take("replaced_admission_id");
        let request_id = locals.take("request_id");
        let old = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT request_id FROM session_admissions WHERE admission_id=?"),
                            Val::tuple([replaced_admission_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !old.is_none()
            && (contains(
                world,
                &call(
                    world,
                    "persistence.sqlite.authority._queue_hold:held_requests",
                    Args::new([conn.clone(), session_id.clone()]),
                )
                .await?,
                &item(world, &old, &Val::Int(0)).await?,
            )
            .await?)
        {
            call(
                world,
                "persistence.sqlite.authority._queue_hold:add_held",
                Args::new([
                    conn.clone(),
                    session_id.clone(),
                    Val::tuple([request_id.clone()]),
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._queue_hold:resume_hold`
fn resume_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let worker_states = world
            .look_up("persistence.sqlite.workers._runtime_workers:worker_states")
            .await?;
        if (world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE target_session_id=? AND status='unknown' LIMIT 1"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?.is_none()) && (!contains(world, &world.call(&worker_states, "__call__", Args::new([conn.clone(), session_id.clone()])).await?, &text("unknown")).await?) {
call(world, "persistence.sqlite.authority._queue_hold:release_hold", Args::new([conn.clone(), session_id.clone()])).await?;
return Ok(Val::Bool(false));
}
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._queue_hold:held_requests",
        held_requests
    ),
    code!(
        "persistence.sqlite.authority._queue_hold:add_held",
        add_held
    ),
    code!(
        "persistence.sqlite.authority._queue_hold:release_hold",
        release_hold
    ),
    code!(
        "persistence.sqlite.authority._queue_hold:inherit_hold",
        inherit_hold
    ),
    code!(
        "persistence.sqlite.authority._queue_hold:resume_hold",
        resume_hold
    ),
];
