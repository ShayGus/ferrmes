//! `cron.incidents` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.incidents:_db_path`
fn db_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .get(
                        &world.look_up("cron.incidents:_executions").await?,
                        "EXECUTIONS_FILE",
                    )
                    .await?,
                world.look_up("cron.incidents:EXECUTIONS_FILE").await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let override_ = thing_2;
            if !override_.is_none() {
                return call(world, "cron.incidents:Path", Args::new([override_.clone()])).await;
            }
        }
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(
                        &call(world, "cron.incidents:get_hermes_home", Args::default()).await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &text("cron"),
            )
            .await?,
            &text("executions.db"),
        )
        .await
    })
}

/// `cron.incidents:_connect`
fn connect(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ensure_cron_dir = world.look_up("cron.jobs:_ensure_cron_dir").await?;
        let open_db = world.look_up("hermes_cli.sqlite_util:open_db").await?;
        let path = call(world, "cron.incidents:_db_path", Args::default()).await?;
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
                    .with("synchronous_full", Val::Bool(true))
                    .with(
                        "initialize",
                        world.look_up("cron.incidents:_initialize_schema").await?,
                    ),
            )
            .await
    })
}

/// `cron.incidents:_initialize_schema`
fn initialize_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let add_column_if_missing = world
            .look_up("hermes_cli.sqlite_util:add_column_if_missing")
            .await?;
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS cron_incidents (\n             id            TEXT PRIMARY KEY,\n             job_id        TEXT NOT NULL,\n             error_sig     TEXT NOT NULL,\n             state         TEXT NOT NULL,\n             failure_type  TEXT NOT NULL DEFAULT 'unknown',\n             first_seen_at TEXT NOT NULL,\n             last_seen_at  TEXT NOT NULL,\n             acked_at      TEXT,\n             alerted_at    TEXT,\n             closed_at     TEXT,\n             error         TEXT NOT NULL,\n             output_file   TEXT\n           )")])).await?;
        world
            .call(
                &add_column_if_missing,
                "__call__",
                Args::new([
                    conn.clone(),
                    text("cron_incidents"),
                    text("alerted_at"),
                    text("alerted_at TEXT"),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "CREATE INDEX IF NOT EXISTS idx_cron_incidents_job ON cron_incidents(job_id)",
                )]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "CREATE INDEX IF NOT EXISTS idx_cron_incidents_state ON cron_incidents(state)",
                )]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.incidents:_transaction`
fn transaction(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transaction = world.look_up("hermes_cli.sqlite_util:transaction").await?;
        let scope_1 = world.look_up("cron.incidents:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &transaction,
                    "__call__",
                    Args::new([call(world, "cron.incidents:_connect", Args::default()).await?]),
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
    code!("cron.incidents:_db_path", db_path),
    code!("cron.incidents:_connect", connect),
    code!("cron.incidents:_initialize_schema", initialize_schema),
    code!("cron.incidents:_transaction", transaction),
];
