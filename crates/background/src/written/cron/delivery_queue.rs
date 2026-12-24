//! `cron.delivery_queue` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.delivery_queue:_prune_terminal_unlocked`
fn prune_terminal_unlocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&conn, "execute", Args::new([text("UPDATE deliveries SET job_json='{}', content=''\n           WHERE status IN ('delivered','failed','unknown','suppressed')\n             AND (job_json != '{}' OR content != '')")])).await?;
        let keep = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(0),
                call(
                    world,
                    "builtins:int",
                    Args::new([world
                        .look_up("cron.delivery_queue:MAX_TERMINAL_DELIVERIES")
                        .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let terminal_count = call(world, "builtins:int", Args::new([item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT COUNT(*) FROM deliveries WHERE status IN ('delivered','failed','unknown','suppressed')")])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?;
        let excess = op(world, Op::Sub, &terminal_count, &keep).await?;
        if ordered(world, &excess, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO delivery_tombstones\n               (execution_id, terminal_status, finished_at)\n               SELECT execution_id, status, finished_at FROM deliveries\n               WHERE status IN ('delivered','failed','unknown','suppressed')\n               ORDER BY julianday(finished_at), finished_at,\n                        julianday(created_at), created_at, execution_id\n               LIMIT ?"), Val::tuple([excess.clone()])])).await?;
            world.call(&conn, "execute", Args::new([text("DELETE FROM deliveries WHERE execution_id IN (\n                 SELECT execution_id FROM deliveries\n                 WHERE status IN ('delivered','failed','unknown','suppressed')\n                 ORDER BY julianday(finished_at), finished_at,\n                          julianday(created_at), created_at, execution_id\n                 LIMIT ?\n               )"), Val::tuple([excess.clone()])])).await?;
        }
        Ok(Val::None)
    })
}

/// `cron.delivery_queue:_initialize_schema`
fn initialize_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let add_column_if_missing = world
            .look_up("hermes_cli.sqlite_util:add_column_if_missing")
            .await?;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("deliveries"), text("delivery_tombstones")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let table = thing_2;
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT sql FROM sqlite_master WHERE type='table' AND name=?"),
                                Val::tuple([table.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if world.is_true(&row).await?
                && (!contains(
                    world,
                    &item(world, &row, &Val::Int(0)).await?,
                    &text("'suppressed'"),
                )
                .await?)
            {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("SAVEPOINT notification_disposition")]),
                    )
                    .await?;
                let mut done_3 = block(async {
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("ALTER TABLE ");
                                shown_4 += &shown(world, &table, ' ', "").await?;
                                shown_4.push_str(" RENAME TO ");
                                shown_4 += &shown(world, &table, ' ', "").await?;
                                shown_4.push_str("_old");
                                Val::from(shown_4)
                            }]),
                        )
                        .await?;
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([world
                                .call(
                                    &item(world, &row, &Val::Int(0)).await?,
                                    "replace",
                                    Args::new([text("'unknown'"), text("'unknown','suppressed'")]),
                                )
                                .await?]),
                        )
                        .await?;
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("INSERT INTO ");
                                shown_5 += &shown(world, &table, ' ', "").await?;
                                shown_5.push_str(" SELECT * FROM ");
                                shown_5 += &shown(world, &table, ' ', "").await?;
                                shown_5.push_str("_old");
                                Val::from(shown_5)
                            }]),
                        )
                        .await?;
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("DROP TABLE ");
                                shown_6 += &shown(world, &table, ' ', "").await?;
                                shown_6.push_str("_old");
                                Val::from(shown_6)
                            }]),
                        )
                        .await?;
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("RELEASE notification_disposition")]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_3 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.name("builtins:BaseException")?).await? {
                        done_3 = block(async {
                            world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text("ROLLBACK TO notification_disposition")]),
                                )
                                .await?;
                            world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text("RELEASE notification_disposition")]),
                                )
                                .await?;
                            return Err(error_7.clone());
                        })
                        .await;
                    }
                }
                done_3?;
            }
        }
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS deliveries (\n             execution_id TEXT PRIMARY KEY,\n             job_json TEXT NOT NULL,\n             content TEXT NOT NULL,\n             for_failure INTEGER NOT NULL DEFAULT 0,\n             status TEXT NOT NULL CHECK(status IN\n               ('pending','delivering','delivered','failed','unknown','suppressed')),\n             owner_process_id TEXT,\n             owner_pid INTEGER,\n             owner_started_at INTEGER,\n             created_at TEXT NOT NULL,\n             finished_at TEXT,\n             error TEXT\n           )")])).await?;
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS delivery_tombstones (\n             execution_id TEXT PRIMARY KEY,\n             terminal_status TEXT NOT NULL CHECK(terminal_status IN\n               ('delivered','failed','unknown','suppressed')),\n             finished_at TEXT\n           )")])).await?;
        world
            .call(
                &add_column_if_missing,
                "__call__",
                Args::new([
                    conn.clone(),
                    text("deliveries"),
                    text("for_failure"),
                    text("for_failure INTEGER NOT NULL DEFAULT 0"),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.delivery_queue:_connect`
fn connect(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let open_db = world.look_up("hermes_cli.sqlite_util:open_db").await?;
        let path = call(world, "cron.delivery_queue:_path", Args::default()).await?;
        let conn = world
            .call(
                &open_db,
                "__call__",
                Args::new([path.clone()])
                    .with("db_label", text("cron/deliveries.db"))
                    .with("synchronous_full", Val::Bool(true))
                    .with(
                        "initialize",
                        world
                            .look_up("cron.delivery_queue:_initialize_schema")
                            .await?,
                    ),
            )
            .await?;
        let mut done_1 = block(async {
            world
                .call(&path, "chmod", Args::new([Val::Int(384)]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_1?;
        Ok(conn.clone())
    })
}

/// `cron.delivery_queue:_transaction`
fn transaction(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transaction = world.look_up("hermes_cli.sqlite_util:transaction").await?;
        let scope_1 = world.look_up("cron.delivery_queue:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &transaction,
                    "__call__",
                    Args::new(
                        [call(world, "cron.delivery_queue:_connect", Args::default()).await?],
                    ),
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

pub(super) static NAMES: Names = &[
    code!(
        "cron.delivery_queue:_prune_terminal_unlocked",
        prune_terminal_unlocked
    ),
    code!("cron.delivery_queue:_initialize_schema", initialize_schema),
    code!("cron.delivery_queue:_connect", connect),
    code!("cron.delivery_queue:_transaction", transaction),
];
