//! `cron.notepad` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.notepad:_current_notepad_file`
fn current_notepad_file(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = world.look_up("cron.notepad:NOTEPAD_FILE").await?;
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
                                &call(world, "cron.notepad:get_hermes_home", Args::default())
                                    .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        &text("cron"),
                    )
                    .await?,
                    &text("notepad.db"),
                )
                .await?
            }
        })
    })
}

/// `cron.notepad:_connect`
fn connect(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ensure_cron_dir = world.look_up("cron.jobs:_ensure_cron_dir").await?;
        let open_db = world.look_up("hermes_cli.sqlite_util:open_db").await?;
        let path = call(world, "cron.notepad:_current_notepad_file", Args::default()).await?;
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
                    .with("db_label", text("cron/notepad.db"))
                    .with(
                        "initialize",
                        world.look_up("cron.notepad:_initialize_schema").await?,
                    ),
            )
            .await
    })
}

/// `cron.notepad:_initialize_schema`
fn initialize_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS cron_notepad (\n             job_id TEXT NOT NULL,\n             key TEXT NOT NULL,\n             value TEXT NOT NULL,\n             updated_at TEXT NOT NULL,\n             PRIMARY KEY (job_id, key)\n           )")])).await?;
        Ok(Val::None)
    })
}

/// `cron.notepad:_transaction`
fn transaction(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transaction = world.look_up("hermes_cli.sqlite_util:transaction").await?;
        let scope_1 = world.look_up("cron.notepad:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .call(
                    &transaction,
                    "__call__",
                    Args::new([call(world, "cron.notepad:_connect", Args::default()).await?]),
                )
                .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let conn = entered_5;
                locals.give(conn.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.notepad:clear_notepad`
fn clear_notepad(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(world, "cron.notepad:_current_notepad_file", Args::default()).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let mut cur = Val::None;
        let scope_1 = call(world, "cron.notepad:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            cur = world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM cron_notepad WHERE job_id=?"),
                        Val::tuple([
                            call(world, "builtins:str", Args::new([job_id.clone()])).await?
                        ]),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.get(&cur, "rowcount").await
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.notepad:_current_notepad_file", current_notepad_file),
    code!("cron.notepad:_connect", connect),
    code!("cron.notepad:_initialize_schema", initialize_schema),
    code!("cron.notepad:_transaction", transaction),
    code!("cron.notepad:clear_notepad", clear_notepad),
];
