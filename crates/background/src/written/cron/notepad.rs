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

/// `cron.notepad:_validate`
fn validate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let key = locals.take("key");
        let value = locals.take("value");
        if !(world
            .is_true(&call(world, "builtins:str", Args::new([job_id.clone()])).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("job_id must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&key).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("key must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([key.clone()])).await?,
            &world.look_up("cron.notepad:MAX_KEY_CHARS").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("key too long (max ");
                        shown_1 += &shown(
                            world,
                            &world.look_up("cron.notepad:MAX_KEY_CHARS").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" characters)");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(&value, "encode", Args::new([text("utf-8")]))
                    .await?]),
            )
            .await?,
            &world.look_up("cron.notepad:MAX_VALUE_BYTES").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("value too large (max ");
                        shown_2 += &shown(
                            world,
                            &world.look_up("cron.notepad:MAX_VALUE_BYTES").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(" bytes per key)");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `cron.notepad:set_note`
fn set_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut job_id = locals.take("job_id");
        let mut key = locals.take("key");
        let mut value = locals.take("value");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:str", Args::new([job_id.clone()])).await?,
                call(world, "builtins:str", Args::new([key.clone()])).await?,
                call(world, "builtins:str", Args::new([value.clone()])).await?,
            ]),
        )
        .await?;
        job_id = part_1;
        key = part_2;
        value = part_3;
        call(
            world,
            "cron.notepad:_validate",
            Args::new([job_id.clone(), key.clone(), value.clone()]),
        )
        .await?;
        let now = world
            .call(
                &call(world, "cron.notepad:_hermes_now", Args::default()).await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let scope_4 = call(world, "cron.notepad:_transaction", Args::default()).await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
let conn = entered_6;
let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT COALESCE(SUM(LENGTH(CAST(key AS BLOB))\n                 + LENGTH(CAST(value AS BLOB))), 0)\n               FROM cron_notepad WHERE job_id=? AND key<>?"), Val::tuple([job_id.clone(), key.clone()])])).await?, "fetchone", Args::default()).await?;
let other_bytes = call(world, "builtins:int", Args::new([item(world, &row, &Val::Int(0)).await?])).await?;
let entry_bytes = op(world, Op::Add, &call(world, "builtins:len", Args::new([world.call(&key, "encode", Args::new([text("utf-8")])).await?])).await?, &call(world, "builtins:len", Args::new([world.call(&value, "encode", Args::new([text("utf-8")])).await?])).await?).await?;
if ordered(world, &op(world, Op::Add, &other_bytes, &entry_bytes).await?, &world.look_up("cron.notepad:MAX_JOB_TOTAL_BYTES").await?, std::cmp::Ordering::is_gt).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("notepad full: job '");
shown_7 += &shown(world, &job_id, ' ', "").await?;
shown_7.push_str("' would exceed ");
shown_7 += &shown(world, &world.look_up("cron.notepad:MAX_JOB_TOTAL_BYTES").await?, ' ', "").await?;
shown_7.push_str(" bytes total; delete unused keys first");
Val::from(shown_7) }])).await?).await);
}
world.call(&conn, "execute", Args::new([text("INSERT INTO cron_notepad (job_id, key, value, updated_at)\n               VALUES (?, ?, ?, ?)\n               ON CONFLICT(job_id, key)\n               DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at"), Val::tuple([job_id.clone(), key.clone(), value.clone(), now.clone()])])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_8 = NewDict::default();
            new_8.put(text("job_id"), job_id.clone());
            new_8.put(text("key"), key.clone());
            new_8.put(text("value"), value.clone());
            new_8.put(text("updated_at"), now.clone());
            new_8.done()
        })
    })
}

/// `cron.notepad:get_note`
fn get_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let key = locals.take("key");
        let mut row = Val::None;
        let scope_1 = call(world, "cron.notepad:_transaction", Args::default()).await?;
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
                                text("SELECT value FROM cron_notepad WHERE job_id=? AND key=?"),
                                Val::tuple([
                                    call(world, "builtins:str", Args::new([job_id.clone()]))
                                        .await?,
                                    call(world, "builtins:str", Args::new([key.clone()])).await?,
                                ]),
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
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(if row.is_none() {
            Val::None
        } else {
            item(world, &row, &text("value")).await?
        })
    })
}

/// `cron.notepad:delete_note`
fn delete_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let key = locals.take("key");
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
                        text("DELETE FROM cron_notepad WHERE job_id=? AND key=?"),
                        Val::tuple([
                            call(world, "builtins:str", Args::new([job_id.clone()])).await?,
                            call(world, "builtins:str", Args::new([key.clone()])).await?,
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
        Ok(Val::Bool(
            ordered(
                world,
                &world.get(&cur, "rowcount").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `cron.notepad:list_notes`
fn list_notes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let mut rows = Val::None;
        let scope_1 = call(world, "cron.notepad:_transaction", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT job_id, key, value, updated_at FROM cron_notepad WHERE job_id=? ORDER BY key"), Val::tuple([call(world, "builtins:str", Args::new([job_id.clone()])).await?])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &rows).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                all_4.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
            }
            all_4
        }))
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
    code!("cron.notepad:_validate", validate),
    code!("cron.notepad:set_note", set_note),
    code!("cron.notepad:get_note", get_note),
    code!("cron.notepad:delete_note", delete_note),
    code!("cron.notepad:list_notes", list_notes),
    code!("cron.notepad:clear_notepad", clear_notepad),
];
