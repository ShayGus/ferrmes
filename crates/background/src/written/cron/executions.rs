//! `cron.executions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.executions:_connect`
fn connect(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ensure_cron_dir = world.look_up("cron.jobs:_ensure_cron_dir").await?;
        let open_db = world.look_up("hermes_cli.sqlite_util:open_db").await?;
        let path = {
            let first_1 = world.look_up("cron.executions:EXECUTIONS_FILE").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &world
                            .call(
                                &call(world, "cron.executions:get_hermes_home", Args::default())
                                    .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        &text("cron"),
                    )
                    .await?,
                    &text("executions.db"),
                )
                .await?
            }
        };
        world
            .call(
                &ensure_cron_dir,
                "__call__",
                Args::new([world.get(&path, "parent").await?]),
            )
            .await?;
        world
            .call(
                &open_db,
                "__call__",
                Args::new([path.clone()])
                    .with("db_label", text("cron/executions.db"))
                    .with(
                        "busy_timeout_ms",
                        world
                            .look_up("cron.executions:LEDGER_BUSY_TIMEOUT_MS")
                            .await?,
                    )
                    .with("synchronous_full", Val::Bool(true))
                    .with(
                        "initialize",
                        world.look_up("cron.executions:_initialize_schema").await?,
                    ),
            )
            .await
    })
}

/// `cron.executions:_initialize_schema`
fn initialize_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let add_column_if_missing = world
            .look_up("hermes_cli.sqlite_util:add_column_if_missing")
            .await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("CREATE TABLE IF NOT EXISTS executions (\n             id TEXT PRIMARY KEY,\n             job_id TEXT NOT NULL,\n             source TEXT NOT NULL,\n             process_id TEXT NOT NULL,\n             pid INTEGER NOT NULL,\n             process_started_at INTEGER,\n             status TEXT NOT NULL CHECK(status IN\n               ");
shown_1 += &shown(world, &world.look_up("cron.executions:_STATUS_CHECK").await?, ' ', "").await?;
shown_1.push_str("),\n             handoff_pending INTEGER NOT NULL DEFAULT 0,\n             handoff_started_at REAL,\n             claimed_at TEXT NOT NULL,\n             started_at TEXT,\n             finished_at TEXT,\n             error TEXT\n           )");
Val::from(shown_1) }])).await?;
        call(
            world,
            "cron.executions:_widen_status_check",
            Args::new([conn.clone()]),
        )
        .await?;
        world
            .call(
                &add_column_if_missing,
                "__call__",
                Args::new([
                    conn.clone(),
                    text("executions"),
                    text("handoff_pending"),
                    text("handoff_pending INTEGER NOT NULL DEFAULT 0"),
                ]),
            )
            .await?;
        world
            .call(
                &add_column_if_missing,
                "__call__",
                Args::new([
                    conn.clone(),
                    text("executions"),
                    text("handoff_started_at"),
                    text("handoff_started_at REAL"),
                ]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_executions_job_claimed ON executions(job_id, claimed_at DESC, id DESC)")])).await?;
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_executions_status_claimed ON executions(status, claimed_at DESC, id DESC)")])).await?;
        world
            .call(
                &add_column_if_missing,
                "__call__",
                Args::new([
                    conn.clone(),
                    text("executions"),
                    text("delivery_outcome"),
                    text("delivery_outcome TEXT"),
                ]),
            )
            .await?;
        world
            .call(
                &add_column_if_missing,
                "__call__",
                Args::new([
                    conn.clone(),
                    text("executions"),
                    text("scheduled_instant"),
                    text("scheduled_instant TEXT"),
                ]),
            )
            .await?;
        world
            .call(
                &add_column_if_missing,
                "__call__",
                Args::new([
                    conn.clone(),
                    text("executions"),
                    text("progress_at"),
                    text("progress_at TEXT"),
                ]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_executions_occurrence ON executions(job_id, scheduled_instant) WHERE status='completed'")])).await?;
        Ok(Val::None)
    })
}

/// `cron.executions:_widen_status_check`
fn widen_status_check(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let current_sql = world.closure(
            "cron.executions:_widen_status_check.<locals>.current_sql",
            &[],
            widen_status_check_current_sql,
            vec![],
            &[("conn", &conn)],
        );
        if contains(
            world,
            &{
                let first_1 = world
                    .call(&current_sql, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("'missed'")
                }
            },
            &text("'missed'"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        world.call(&conn.get(), "commit", Args::default()).await?;
        world
            .call(&conn.get(), "execute", Args::new([text("BEGIN IMMEDIATE")]))
            .await?;
        let mut done_2 = block(async {
            let old_sql = {
                let first_3 = world
                    .call(&current_sql, "__call__", Args::default())
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("'missed'")
                }
            };
            if !contains(world, &old_sql, &text("'missed'")).await? {
                let columns = world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(
                                world,
                                &world
                                    .call(
                                        &conn.get(),
                                        "execute",
                                        Args::new([text("PRAGMA table_info(executions)")]),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let r = thing_6;
                                all_4.push(item(world, &r, &Val::Int(1)).await?);
                            }
                            all_4
                        })]),
                    )
                    .await?;
                world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([text(
                            "ALTER TABLE executions RENAME TO executions_pre_widen",
                        )]),
                    )
                    .await?;
                world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([world
                            .call(
                                &old_sql,
                                "replace",
                                Args::new([
                                    text("'unknown')"),
                                    text("'unknown','cancelled','missed')"),
                                    Val::Int(1),
                                ]),
                            )
                            .await?]),
                    )
                    .await?;
                world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("INSERT INTO executions (");
                            shown_7 += &shown(world, &columns, ' ', "").await?;
                            shown_7.push_str(") SELECT ");
                            shown_7 += &shown(world, &columns, ' ', "").await?;
                            shown_7.push_str(" FROM executions_pre_widen");
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([text("DROP TABLE executions_pre_widen")]),
                    )
                    .await?;
            }
            world.call(&conn.get(), "commit", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_2 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:BaseException")?).await? {
                done_2 = block(async {
                    world.call(&conn.get(), "rollback", Args::default()).await?;
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        done_2?;
        Ok(Val::None)
    })
}

/// `cron.executions:_widen_status_check.<locals>.current_sql`
fn widen_status_check_current_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let row = world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT sql FROM sqlite_master WHERE type='table' AND name='executions'")])).await?, "fetchone", Args::default()).await?;
        Ok(if !row.is_none() {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `cron.executions:_transaction`
fn transaction(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transaction = world.look_up("hermes_cli.sqlite_util:transaction").await?;
        let scope_1 = world.look_up("cron.executions:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &transaction,
                    "__call__",
                    Args::new([call(world, "cron.executions:_connect", Args::default()).await?]),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                locals.give(conn.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `cron.executions:_fetch`
fn fetch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM executions WHERE id=?"),
                            Val::tuple([execution_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if !row.is_none() {
            call(world, "builtins:dict", Args::new([row.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `cron.executions:_process_start_time`
fn process_start_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let get_process_start_time = world
                .look_up("gateway.status:get_process_start_time")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &get_process_start_time,
                        "__call__",
                        Args::new([pid.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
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

/// `cron.executions:_live_owner_stale_after_seconds`
fn live_owner_stale_after_seconds(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cron_inactivity_seconds = world
            .look_up("cron.scheduler:_cron_inactivity_seconds")
            .await?;
        let get_script_timeout = world
            .look_up("cron.scheduler_script:_get_script_timeout")
            .await?;
        let inactivity = call(
            world,
            "builtins:float",
            Args::new([world
                .call(&cron_inactivity_seconds, "__call__", Args::default())
                .await?]),
        )
        .await?;
        if !(world
            .is_true(&call(world, "math:isfinite", Args::new([inactivity.clone()])).await?)
            .await?)
            || (ordered(world, &inactivity, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:max",
            Args::new([
                op(
                    world,
                    Op::Mul,
                    &inactivity,
                    &world
                        .look_up("cron.executions:CLAIM_TTL_INACTIVITY_HEADROOM")
                        .await?,
                )
                .await?,
                call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(&get_script_timeout, "__call__", Args::default())
                        .await?]),
                )
                .await?,
                world
                    .look_up("cron.executions:LIVE_OWNER_STALE_CLAIM_FLOOR_SECONDS")
                    .await?,
            ]),
        )
        .await
    })
}

/// `cron.executions:_claim_age_seconds`
fn claim_age_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claimed_at = locals.take("claimed_at");
        world
            .call(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "cron.executions:_hermes_now", Args::default()).await?,
                    &world
                        .call(
                            &world.look_up("cron.executions:datetime").await?,
                            "fromisoformat",
                            Args::new([claimed_at.clone()]),
                        )
                        .await?,
                )
                .await?,
                "total_seconds",
                Args::default(),
            )
            .await
    })
}

/// `cron.executions:_stale_age_seconds`
fn stale_age_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claimed_at = locals.take("claimed_at");
        let progress_at = locals.take("progress_at");
        call(
            world,
            "cron.executions:_claim_age_seconds",
            Args::new([{
                let first_1 = progress_at.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    claimed_at.clone()
                }
            }]),
        )
        .await
    })
}

/// `cron.executions:_prune_unlocked`
fn prune_unlocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&conn, "execute", Args::new([text("DELETE FROM executions WHERE id IN (\n             SELECT id FROM executions\n             WHERE status IN ('completed','failed','unknown','cancelled','missed')\n             ORDER BY julianday(finished_at) DESC, finished_at DESC,\n                      julianday(claimed_at) DESC, claimed_at DESC, id DESC LIMIT -1 OFFSET ?\n           )"), Val::tuple([call(world, "builtins:max", Args::new([Val::Int(0), call(world, "builtins:int", Args::new([world.look_up("cron.executions:MAX_TERMINAL_EXECUTIONS").await?])).await?])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `cron.executions:_recoverable_row`
fn recoverable_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let job_id = locals.take("job_id");
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, process_id, pid, process_started_at FROM executions\n           WHERE id=? AND job_id=? AND status IN ('claimed','running','unknown')"), Val::tuple([call(world, "builtins:str", Args::new([execution_id.clone()])).await?, call(world, "builtins:str", Args::new([job_id.clone()])).await?])])).await?, "fetchone", Args::default()).await
    })
}

/// `cron.executions:_row_owner_live`
fn row_owner_live(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        if equal(
            world,
            &item(world, &row, &text("process_id")).await?,
            &world.look_up("cron.executions:_PROCESS_ID").await?,
        )
        .await?
        {
            return Ok(Val::Bool(
                !equal(
                    world,
                    &item(world, &row, &text("status")).await?,
                    &text("unknown"),
                )
                .await?,
            ));
        }
        call(
            world,
            "cron.executions:_owner_is_live",
            Args::new([
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("pid")).await?]),
                )
                .await?,
                item(world, &row, &text("process_started_at")).await?,
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.executions:_connect", connect),
    code!("cron.executions:_initialize_schema", initialize_schema),
    code!("cron.executions:_widen_status_check", widen_status_check),
    code!("cron.executions:_transaction", transaction),
    code!("cron.executions:_fetch", fetch),
    code!("cron.executions:_process_start_time", process_start_time),
    code!(
        "cron.executions:_live_owner_stale_after_seconds",
        live_owner_stale_after_seconds
    ),
    code!("cron.executions:_claim_age_seconds", claim_age_seconds),
    code!("cron.executions:_stale_age_seconds", stale_age_seconds),
    code!("cron.executions:_prune_unlocked", prune_unlocked),
    code!("cron.executions:_recoverable_row", recoverable_row),
    code!("cron.executions:_row_owner_live", row_owner_live),
];
