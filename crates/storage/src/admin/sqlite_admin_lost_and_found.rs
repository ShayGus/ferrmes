//! `persistence.sqlite.admin._lost_and_found` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.admin._lost_and_found:_parse_sqlite3_cli_version`
fn parse_sqlite3_cli_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let binary = locals.take("binary");
        let mut probe = Val::None;
        let mut done_1 = block(async {
            probe = call(
                world,
                "subprocess:run",
                Args::new([list(vec![binary.clone(), text("--version")])])
                    .with("capture_output", Val::Bool(true))
                    .with("timeout", Val::Int(30))
                    .with("check", Val::Bool(false)),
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
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                ]),
            )
            .await?
            {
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
        if !equal(world, &world.get(&probe, "returncode").await?, &Val::Int(0)).await? {
            return Ok(Val::None);
        }
        let match_ = call(
            world,
            "re:search",
            Args::new([
                Val::from(vec![
                    40, 92, 100, 43, 41, 92, 46, 40, 92, 100, 43, 41, 92, 46, 40, 92, 100, 43, 41,
                ]),
                world.get(&probe, "stdout").await?,
            ]),
        )
        .await?;
        if match_.is_none() {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:int",
                Args::new([world
                    .call(&match_, "group", Args::new([Val::Int(1)]))
                    .await?]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([world
                    .call(&match_, "group", Args::new([Val::Int(2)]))
                    .await?]),
            )
            .await?,
            call(
                world,
                "builtins:int",
                Args::new([world
                    .call(&match_, "group", Args::new([Val::Int(3)]))
                    .await?]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.admin._lost_and_found:find_sqlite3_cli_refusal`
fn find_sqlite3_cli_refusal(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:dict",
            Args::new([world
                .look_up("persistence.sqlite.admin._lost_and_found:_last_cli_refusal")
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._lost_and_found:find_sqlite3_cli`
fn find_sqlite3_cli(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        put_global(
            world,
            "persistence.sqlite.admin._lost_and_found",
            "_last_cli_refusal",
            NewDict::default().done(),
        )
        .await?;
        let binary = call(world, "shutil:which", Args::new([text("sqlite3")])).await?;
        if binary.is_none() {
            put_global(
                world,
                "persistence.sqlite.admin._lost_and_found",
                "_last_cli_refusal",
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("reason"), text("missing"));
                    new_1.done()
                },
            )
            .await?;
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.admin._lost_and_found:_cli_supports_recover",
                    Args::new([binary.clone()]),
                )
                .await?,
            )
            .await?)
        {
            put_global(
                world,
                "persistence.sqlite.admin._lost_and_found",
                "_last_cli_refusal",
                {
                    let new_2 = NewDict::default();
                    new_2.put(text("reason"), text("no_dbpage"));
                    new_2.put(text("binary"), binary.clone());
                    new_2.done()
                },
            )
            .await?;
            return Ok(Val::None);
        }
        let version = call(
            world,
            "persistence.sqlite.admin._lost_and_found:_parse_sqlite3_cli_version",
            Args::new([binary.clone()]),
        )
        .await?;
        if !version.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._lost_and_found:_wal_reset_vulnerable",
                        Args::new([version.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            let version_str = world
                .call(
                    &text("."),
                    "join",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(world, &version).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let part = thing_5;
                            all_3.push(
                                call(world, "builtins:str", Args::new([part.clone()])).await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?;
            world.call(&world.look_up("persistence.sqlite.admin._lost_and_found:logger").await?, "warning", Args::new([text("sqlite3 CLI %s reports version %s, which still carries the WAL-reset opener bug; refusing to use it for salvage"), binary.clone(), version_str.clone()])).await?;
            put_global(world, "persistence.sqlite.admin._lost_and_found", "_last_cli_refusal", { let new_6 = NewDict::default();
new_6.put(text("reason"), text("wal_reset_vulnerable"));
new_6.put(text("binary"), binary.clone());
new_6.put(text("version"), version_str.clone());
new_6.put(text("detail"), op(world, Op::Add, &{ let mut shown_7 = String::new();
shown_7.push_str("reports version ");
shown_7 += &shown(world, &version_str, ' ', "").await?;
shown_7.push_str(", which has ");
Val::from(shown_7) }, &world.look_up("persistence.sqlite.admin._lost_and_found:_WAL_RESET_VULNERABLE_GUIDANCE").await?).await?);
new_6.done() }).await?;
            return Ok(Val::None);
        }
        Ok(binary.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:_cli_supports_recover`
fn cli_supports_recover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let binary = locals.take("binary");
        let scratch_dir = call(
            world,
            "tempfile:mkdtemp",
            Args::default().with("prefix", text("hermes-recover-probe-")),
        )
        .await?;
        let scratch = op(
            world,
            Op::Div,
            &call(
                world,
                "persistence.sqlite.admin._lost_and_found:Path",
                Args::new([scratch_dir.clone()]),
            )
            .await?,
            &text("probe.db"),
        )
        .await?;
        let mut done_1 = block(async {
            let conn = call(
                world,
                "sqlite3:connect",
                Args::new([call(world, "builtins:str", Args::new([scratch.clone()])).await?]),
            )
            .await?;
            let done_2 = block(async {
                world
                    .call(&conn, "execute", Args::new([text("CREATE TABLE t (x)")]))
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("INSERT INTO t VALUES (1)")]),
                    )
                    .await?;
                world.call(&conn, "commit", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                world.call(&conn, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            done_2?;
            let probe = call(
                world,
                "subprocess:run",
                Args::new([list(vec![
                    binary.clone(),
                    text("-readonly"),
                    call(world, "builtins:str", Args::new([scratch.clone()])).await?,
                    text(".recover"),
                ])])
                .with("capture_output", Val::Bool(true))
                .with("timeout", Val::Int(30))
                .with("check", Val::Bool(false)),
            )
            .await?;
            return Ok(Flow::Return(Val::Bool(
                (equal(world, &world.get(&probe, "returncode").await?, &Val::Int(0)).await?)
                    && (!contains(
                        world,
                        &world.get(&probe, "stderr").await?,
                        &Val::from(vec![
                            115, 113, 108, 105, 116, 101, 95, 100, 98, 112, 97, 103, 101,
                        ]),
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                    world.look_up("sqlite3:Error").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        block(async {
            call(
                world,
                "shutil:rmtree",
                Args::new([scratch_dir.clone()]).with("ignore_errors", Val::Bool(true)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._lost_and_found:run_cli_lost_and_found_recover`
fn run_cli_lost_and_found_recover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let lf_path = locals.take("lf_path");
        let sqlite3_bin = locals.take("sqlite3_bin");
        let timeout = locals.take("timeout");
        let mut attempts = call(
            world,
            "persistence.sqlite.admin._lost_and_found:_cli_recover_attempts",
            Args::new([source.clone(), lf_path.clone(), sqlite3_bin.clone()])
                .with("timeout", timeout.clone()),
        )
        .await?;
        if world
            .is_true(
                &item(
                    world,
                    &item(world, &attempts, &Val::Int(-1)).await?,
                    &text("usable"),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("binary"), sqlite3_bin.clone());
                new_1.put(text("attempts"), attempts.clone());
                new_1.done()
            });
        }
        if {
            let mut found_6 = false;
            let mut each_8 = Each::of(world, &attempts).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let a = thing_9;
                if contains(
                    world,
                    &item(world, &a, &text("dump_stderr_tail")).await?,
                    &text("not a database"),
                )
                .await?
                {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        } {
            let scope_2 = world
                .call(&source, "open", Args::new([text("r+b")]))
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = entered_4;
                world
                    .call(
                        &handle,
                        "write",
                        Args::new([call(
                            world,
                            "builtins:bytes",
                            Args::new([world
                                .look_up(
                                    "persistence.sqlite.admin._lost_and_found:SQLITE_HEADER_LENGTH",
                                )
                                .await?]),
                        )
                        .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            attempts = change(
                world,
                Op::Add,
                &attempts,
                &call(
                    world,
                    "persistence.sqlite.admin._lost_and_found:_cli_recover_attempts",
                    Args::new([source.clone(), lf_path.clone(), sqlite3_bin.clone()])
                        .with("timeout", timeout.clone()),
                )
                .await?,
            )
            .await?;
            if world
                .is_true(
                    &item(
                        world,
                        &item(world, &attempts, &Val::Int(-1)).await?,
                        &text("usable"),
                    )
                    .await?,
                )
                .await?
            {
                return Ok({
                    let new_5 = NewDict::default();
                    new_5.put(text("binary"), sqlite3_bin.clone());
                    new_5.put(text("attempts"), attempts.clone());
                    new_5.put(text("header_zeroed"), Val::Bool(true));
                    new_5.done()
                });
            }
        }
        let details = world
            .call(
                &text("; "),
                "join",
                Args::new([list({
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(world, &attempts).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let a = thing_12;
                        all_10.push(
                            world
                                .call(
                                    &{
                                        let mut shown_13 = String::new();
                                        shown_13.push_str("[");
                                        shown_13 += &shown(
                                            world,
                                            &item(world, &a, &text("command")).await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_13.push_str("] dump rc=");
                                        shown_13 += &shown(
                                            world,
                                            &item(world, &a, &text("dump_returncode")).await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_13.push_str(" load rc=");
                                        shown_13 += &shown(
                                            world,
                                            &item(world, &a, &text("load_returncode")).await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_13.push_str(" ");
                                        shown_13 += &shown(
                                            world,
                                            &{
                                                let first_14 =
                                                    item(world, &a, &text("dump_stderr_tail"))
                                                        .await?;
                                                if world.is_true(&first_14).await? {
                                                    first_14
                                                } else {
                                                    item(world, &a, &text("load_stderr_tail"))
                                                        .await?
                                                }
                                            },
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_13)
                                    },
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        );
                    }
                    all_10
                })]),
            )
            .await?;
        return Err(raised(
            world,
            &call(
                world,
                "persistence.sqlite.admin._lost_and_found:LostAndFoundError",
                Args::new([{
                    let mut shown_15 = String::new();
                    shown_15.push_str(
                        "sqlite3 .recover did not produce a usable lost_and_found database: ",
                    );
                    shown_15 += &shown(world, &details, ' ', "").await?;
                    Val::from(shown_15)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.admin._lost_and_found:_cli_recover_attempts`
fn cli_recover_attempts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let lf_path = locals.take("lf_path");
        let sqlite3_bin = locals.take("sqlite3_bin");
        let timeout = locals.take("timeout");
        let attempts = list(vec![]);
        let mut dump_stderr = Val::None;
        let mut dump = Val::None;
        let mut load = Val::None;
        let mut _unused = Val::None;
        let mut load_err = Val::None;
        let mut tail_size = Val::None;
        let mut dump_err = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text(".recover --ignore-freelist"), text(".recover")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let command = thing_2;
            if world
                .is_true(&world.call(&lf_path, "exists", Args::default()).await?)
                .await?
            {
                world.call(&lf_path, "unlink", Args::default()).await?;
            }
            let scope_3 = call(
                world,
                "tempfile:TemporaryFile",
                Args::default().with("prefix", text("hermes-recover-dump-stderr-")),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                dump_stderr = entered_5;
                dump = call(
                    world,
                    "subprocess:Popen",
                    Args::new([list(vec![
                        sqlite3_bin.clone(),
                        text("-readonly"),
                        call(world, "builtins:str", Args::new([source.clone()])).await?,
                        command.clone(),
                    ])])
                    .with("stdout", world.look_up("subprocess:PIPE").await?)
                    .with("stderr", dump_stderr.clone()),
                )
                .await?;
                load = call(
                    world,
                    "subprocess:Popen",
                    Args::new([list(vec![
                        sqlite3_bin.clone(),
                        call(world, "builtins:str", Args::new([lf_path.clone()])).await?,
                    ])])
                    .with("stdin", world.get(&dump, "stdout").await?)
                    .with("stdout", world.look_up("subprocess:DEVNULL").await?)
                    .with("stderr", world.look_up("subprocess:PIPE").await?),
                )
                .await?;
                if !(!world.get(&dump, "stdout").await?.is_none()) {
                    return Err(raised(
                        world,
                        &call(world, "builtins:AssertionError", Args::default()).await?,
                    )
                    .await);
                }
                world
                    .call(&world.get(&dump, "stdout").await?, "close", Args::default())
                    .await?;
                let mut done_6 = block(async {
                    let [part_7, part_8] = unpack(
                        world,
                        &world
                            .call(
                                &load,
                                "communicate",
                                Args::default().with("timeout", timeout.clone()),
                            )
                            .await?,
                    )
                    .await?;
                    _unused = part_7;
                    load_err = part_8;
                    world
                        .call(&dump, "wait", Args::default().with("timeout", Val::Int(60)))
                        .await?;
                    world
                        .call(
                            &dump_stderr,
                            "seek",
                            Args::new([Val::Int(0), world.look_up("os:SEEK_END").await?]),
                        )
                        .await?;
                    tail_size = call(
                        world,
                        "builtins:min",
                        Args::new([
                            world.call(&dump_stderr, "tell", Args::default()).await?,
                            Val::Int(65_536),
                        ]),
                    )
                    .await?;
                    world
                        .call(
                            &dump_stderr,
                            "seek",
                            Args::new([
                                negative(world, &tail_size).await?,
                                world.look_up("os:SEEK_END").await?,
                            ]),
                        )
                        .await?;
                    dump_err = world.call(&dump_stderr, "read", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_9) = &done_6 {
                    let error_9 = error_9.clone();
                    if takes(
                        world,
                        &error_9,
                        &world.look_up("subprocess:TimeoutExpired").await?,
                    )
                    .await?
                    {
                        done_6 = block(async {
                            world.call(&dump, "kill", Args::default()).await?;
                            world.call(&load, "kill", Args::default()).await?;
                            world.call(&dump, "wait", Args::default()).await?;
                            world.call(&load, "wait", Args::default()).await?;
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "persistence.sqlite.admin._lost_and_found:LostAndFoundError",
                                    Args::new([{
                                        let mut shown_10 = String::new();
                                        shown_10.push_str("sqlite3 .recover timed out after ");
                                        shown_10 += &shown(world, &timeout, ' ', ".0f").await?;
                                        shown_10.push_str("s");
                                        Val::from(shown_10)
                                    }]),
                                )
                                .await?,
                            )
                            .await);
                        })
                        .await;
                    }
                }
                done_6?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            world.call(&attempts, "append", Args::new([{ let new_11 = NewDict::default();
new_11.put(text("command"), command.clone());
new_11.put(text("dump_returncode"), world.get(&dump, "returncode").await?);
new_11.put(text("load_returncode"), world.get(&load, "returncode").await?);
new_11.put(text("dump_stderr_tail"), item(world, &world.call(&dump_err, "decode", Args::new([text("utf-8"), text("replace")])).await?, &slice(world, Val::Int(-2000), Val::None, Val::None).await?).await?);
new_11.put(text("load_stderr_tail"), item(world, &world.call(&load_err, "decode", Args::new([text("utf-8"), text("replace")])).await?, &slice(world, Val::Int(-2000), Val::None, Val::None).await?).await?);
new_11.put(text("usable"), call(world, "persistence.sqlite.admin._lost_and_found:_lost_and_found_db_usable", Args::new([lf_path.clone()])).await?);
new_11.done() }])).await?;
            if world
                .is_true(
                    &item(
                        world,
                        &item(world, &attempts, &Val::Int(-1)).await?,
                        &text("usable"),
                    )
                    .await?,
                )
                .await?
            {
                break;
            }
        }
        Ok(attempts.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:_lost_and_found_db_usable`
fn lost_and_found_db_usable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lf_path = locals.take("lf_path");
        if !(world
            .is_true(&world.call(&lf_path, "exists", Args::default()).await?)
            .await?)
            || (equal(
                world,
                &world
                    .get(
                        &world.call(&lf_path, "stat", Args::default()).await?,
                        "st_size",
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let conn = call(
                world,
                "sqlite3:connect",
                Args::new([call(world, "builtins:str", Args::new([lf_path.clone()])).await?]),
            )
            .await?;
            let done_2 = block(async {
                return Ok(Flow::Return(Val::Bool(
                    !world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text(
                                        "SELECT 1 FROM sqlite_master WHERE type='table' LIMIT 1",
                                    )]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?
                        .is_none(),
                )));
            })
            .await;
            block(async {
                world.call(&conn, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            match done_2? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `persistence.sqlite.admin._lost_and_found:_notnull_defaults`
fn notnull_defaults(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let substitutes = NewDict::default().done();
        let mut declared = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("PRAGMA table_info(\"");
                            shown_5 += &shown(world, &table, ' ', "").await?;
                            shown_5.push_str("\")");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let index = part_3;
            let row = part_4;
            if !(world
                .is_true(&item(world, &row, &Val::Int(3)).await?)
                .await?)
            {
                continue;
            }
            if !item(world, &row, &Val::Int(4)).await?.is_none() {
                put_item(
                    world,
                    &substitutes,
                    &index,
                    call(
                        world,
                        "persistence.sqlite.admin._lost_and_found:_parse_sql_default",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &Val::Int(4)).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
            } else {
                declared = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_6 = item(world, &row, &Val::Int(2)).await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "upper",
                        Args::default(),
                    )
                    .await?;
                put_item(
                    world,
                    &substitutes,
                    &index,
                    if (contains(world, &declared, &text("INT")).await?)
                        || (contains(world, &declared, &text("REAL")).await?)
                    {
                        Val::Int(0)
                    } else {
                        text("")
                    },
                )
                .await?;
            }
        }
        Ok(substitutes.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:_parse_sql_default`
fn parse_sql_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        if world
            .is_true(
                &world
                    .call(&text_, "startswith", Args::new([text("'")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&text_, "endswith", Args::new([text("'")]))
                        .await?,
                )
                .await?
        {
            return item(
                world,
                &text_,
                &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
            )
            .await;
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let cast = thing_2;
            let mut done_3 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(&cast, "__call__", Args::new([text_.clone()]))
                        .await?,
                ));
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Return(value) => return Ok(value),
                Flow::Continue => continue,
                Flow::Next | Flow::Break => {}
            }
        }
        Ok(text_.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:_is_session_id`
fn is_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "persistence.sqlite.admin._lost_and_found:is_known_session_id",
                    Args::new([value.clone()]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:_looks_like_source`
fn looks_like_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_3 = call(world, "builtins:bool", Args::new([value.clone()])).await?;
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(
                        world
                            .is_instance(&value, &world.name("builtins:str")?)
                            .await?,
                    );
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(contains(world, &world.look_up("persistence.sqlite.admin._lost_and_found:KNOWN_SOURCES").await?, &value).await?);
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                call(
                                    world,
                                    "builtins:bool",
                                    Args::new([call(
                                        world,
                                        "re:fullmatch",
                                        Args::new([text("[a-z][a-z0-9_-]{0,31}"), value.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:_session_source_index`
fn session_source_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cells = locals.take("cells");
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([cells.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._lost_and_found:_looks_like_source",
                        Args::new([item(world, &cells, &Val::Int(1)).await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Int(1));
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([cells.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._lost_and_found:_looks_like_source",
                        Args::new([item(world, &cells, &Val::Int(3)).await?]),
                    )
                    .await?,
                )
                .await?
            && {
                let mut found_1 = true;
                let mut each_3 = Each::of(
                    world,
                    &item(
                        world,
                        &cells,
                        &slice(world, Val::Int(1), Val::Int(3), Val::None).await?,
                    )
                    .await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let v = thing_4;
                    if !(v.is_none() || world.is_instance(&v, &world.name("builtins:int")?).await?)
                    {
                        found_1 = false;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Ok(Val::Int(3));
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._lost_and_found:classify_lost_and_found_row`
fn classify_lost_and_found_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let nfield = locals.take("nfield");
        let cells = locals.take("cells");
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([cells.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (item(world, &cells, &Val::Int(0)).await?.is_none())
        {
            let is_message = {
                let first_3 = Val::Bool(
                    world
                        .is_instance(
                            &item(world, &cells, &Val::Int(1)).await?,
                            &world.name("builtins:str")?,
                        )
                        .await?,
                );
                if world.is_true(&first_3).await? {
                    {
                        let first_2 = item(world, &cells, &Val::Int(1)).await?;
                        if world.is_true(&first_2).await? {
                            {
                                let first_1 = Val::Bool(
                                    world
                                        .is_instance(
                                            &item(world, &cells, &Val::Int(2)).await?,
                                            &world.name("builtins:str")?,
                                        )
                                        .await?,
                                );
                                if world.is_true(&first_1).await? {
                                    Val::Bool(contains(world, &world.look_up("persistence.sqlite.admin._lost_and_found:MESSAGE_ROLES").await?, &item(world, &cells, &Val::Int(2)).await?).await?)
                                } else {
                                    first_1
                                }
                            }
                        } else {
                            first_2
                        }
                    }
                } else {
                    first_3
                }
            };
            return Ok(if world.is_true(&is_message).await? {
                text("messages")
            } else {
                Val::None
            });
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.admin._lost_and_found:_is_session_id",
                    Args::new([if world.is_true(&cells).await? {
                        item(world, &cells, &Val::Int(0)).await?
                    } else {
                        Val::None
                    }]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let second = if ordered(
            world,
            &call(world, "builtins:len", Args::new([cells.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            item(world, &cells, &Val::Int(1)).await?
        } else {
            Val::None
        };
        if equal(
            world,
            &nfield,
            &world
                .look_up("persistence.sqlite.admin._lost_and_found:SESSION_MODEL_USAGE_NFIELD")
                .await?,
        )
        .await?
        {
            return Ok(
                if world
                    .is_instance(&second, &world.name("builtins:str")?)
                    .await?
                    && world.is_true(&second).await?
                {
                    text("session_model_usage")
                } else {
                    Val::None
                },
            );
        }
        if (ordered(
            world,
            &nfield,
            &world
                .look_up("persistence.sqlite.admin._lost_and_found:SESSIONS_LEGACY_MINIMAL_NFIELD")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (!call(
                world,
                "persistence.sqlite.admin._lost_and_found:_session_source_index",
                Args::new([cells.clone()]),
            )
            .await?
            .is_none())
        {
            return Ok(text("sessions"));
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._lost_and_found:_heuristic_started_at`
fn heuristic_started_at(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cells = locals.take("cells");
        let mut each_1 = Each::of(world, &cells).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            if world
                .is_instance(
                    &value,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?
                && ('compare: {
                    let side_5 = world
                        .look_up("persistence.sqlite.admin._lost_and_found:_EPOCH_LOW")
                        .await?;
                    let side_3 = call(world, "builtins:float", Args::new([value.clone()])).await?;
                    if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_4 = world
                        .look_up("persistence.sqlite.admin._lost_and_found:_EPOCH_HIGH")
                        .await?;
                    if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                })
            {
                return call(world, "builtins:float", Args::new([value.clone()])).await;
            }
        }
        Ok(Val::Float(0.0))
    })
}

/// `persistence.sqlite.admin._lost_and_found:_insert_prefix_row`
fn insert_prefix_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dest = locals.take("dest");
        let table = locals.take("table");
        let dest_columns = locals.take("dest_columns");
        let mut values = locals.take("values");
        let notnull_substitutes = locals.take("notnull_substitutes");
        if world.is_true(&notnull_substitutes).await? {
            values = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([values.clone()])).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let index = part_4;
                    let value = part_5;
                    all_1.push(
                        if value.is_none()
                            && (contains(world, &notnull_substitutes, &index).await?)
                        {
                            item(world, &notnull_substitutes, &index).await?
                        } else {
                            value.clone()
                        },
                    );
                }
                all_1
            });
        }
        call(
            world,
            "persistence.sqlite.admin._lost_and_found:_execute_insert",
            Args::new([
                dest.clone(),
                table.clone(),
                item(
                    world,
                    &dest_columns,
                    &slice(
                        world,
                        Val::None,
                        call(world, "builtins:len", Args::new([values.clone()])).await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                values.clone(),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._lost_and_found:_sessions_prefix_columns`
fn sessions_prefix_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let columns = locals.take("columns");
        let defaults = locals.take("defaults");
        let cells = locals.take("cells");
        let runtime_columns = list(vec![text("runtime_revision"), text("runtime_generation")]);
        let base_columns = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &columns).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let c = thing_3;
                if !(!contains(world, &runtime_columns, &c).await?) {
                    continue;
                }
                all_1.push(c.clone());
            }
            all_1
        });
        let ordered_ = if equal(
            world,
            &call(
                world,
                "persistence.sqlite.admin._lost_and_found:_session_source_index",
                Args::new([cells.clone()]),
            )
            .await?,
            &Val::Int(3),
        )
        .await?
        {
            list({
                let mut all_4 = Vec::new();
                all_4.push(item(world, &base_columns, &Val::Int(0)).await?);
                all_4.extend(world.items(&runtime_columns).await?);
                all_4.extend(
                    world
                        .items(
                            &item(
                                world,
                                &base_columns,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?,
                        )
                        .await?,
                );
                all_4
            })
        } else {
            list({
                let mut all_5 = Vec::new();
                all_5.extend(world.items(&base_columns).await?);
                all_5.extend(world.items(&runtime_columns).await?);
                all_5
            })
        };
        let named_defaults = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(
                world,
                &world.call(&defaults, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let i = part_9;
                let value = part_10;
                new_6.put(item(world, &columns, &i).await?, value.clone());
            }
            new_6.done()
        };
        Ok(Val::tuple([ordered_.clone(), {
            let new_11 = NewDict::default();
            let mut each_12 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([ordered_.clone()])).await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15] = unpack(world, &thing_13).await?;
                let i = part_14;
                let c = part_15;
                if !(contains(world, &named_defaults, &c).await?) {
                    continue;
                }
                new_11.put(i.clone(), item(world, &named_defaults, &c).await?);
            }
            new_11.done()
        }]))
    })
}

/// `persistence.sqlite.admin._lost_and_found:_declared_types`
fn declared_types(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("PRAGMA table_info(\"");
                            shown_4 += &shown(world, &table, ' ', "").await?;
                            shown_4.push_str("\")");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                new_1.put(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &Val::Int(1)).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_5 = item(world, &row, &Val::Int(2)).await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:_type_conflicts`
fn type_conflicts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let declared = locals.take("declared");
        if value.is_none() {
            return Ok(Val::Bool(false));
        }
        let affinity = world.call(&declared, "upper", Args::default()).await?;
        if (contains(world, &affinity, &text("CHAR")).await?)
            || (contains(world, &affinity, &text("CLOB")).await?)
            || (contains(world, &affinity, &text("TEXT")).await?)
        {
            return Ok(Val::Bool(
                !(world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?),
            ));
        }
        if (contains(world, &affinity, &text("REAL")).await?)
            || (contains(world, &affinity, &text("FLOA")).await?)
            || (contains(world, &affinity, &text("DOUB")).await?)
        {
            return Ok(Val::Bool(
                !(world
                    .is_instance(&value, &world.name("builtins:float")?)
                    .await?),
            ));
        }
        if contains(world, &affinity, &text("INT")).await? {
            return Ok(Val::Bool(
                !(world
                    .is_instance(&value, &world.name("builtins:int")?)
                    .await?),
            ));
        }
        Ok(Val::Bool(false))
    })
}

/// `persistence.sqlite.admin._lost_and_found:_is_epoch`
fn is_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_4 = Val::Bool(
                world
                    .is_instance(
                        &value,
                        &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                    )
                    .await?,
            );
            if world.is_true(&first_4).await? {
                Val::Bool('compare: {
                    let side_3 = world
                        .look_up("persistence.sqlite.admin._lost_and_found:_EPOCH_LOW")
                        .await?;
                    let side_1 = call(world, "builtins:float", Args::new([value.clone()])).await?;
                    if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_2 = world
                        .look_up("persistence.sqlite.admin._lost_and_found:_EPOCH_HIGH")
                        .await?;
                    if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                })
            } else {
                first_4
            }
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:_is_nonempty_str`
fn is_nonempty_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                call(world, "builtins:bool", Args::new([value.clone()])).await?
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:<lambda>:441`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("persistence.sqlite.admin._lost_and_found:MESSAGE_ROLES")
                    .await?,
                &value,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.admin._lost_and_found:_sentinel_holds`
fn sentinel_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let value = locals.take("value");
        let rule = world
            .call(
                &world
                    .look_up("persistence.sqlite.admin._lost_and_found:_SENTINEL_RULES")
                    .await?,
                "get",
                Args::new([name.clone()]),
            )
            .await?;
        Ok(if world.is_true(&rule).await? {
            world
                .call(&rule, "__call__", Args::new([value.clone()]))
                .await?
        } else {
            Val::Bool(true)
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:_is_token`
fn is_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .look_up("persistence.sqlite.admin._lost_and_found:_TOKEN_PATTERN")
                        .await?,
                    "match",
                    Args::new([value.clone()]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._lost_and_found:_is_json_start`
fn is_json_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(Val::Bool(
            contains(
                world,
                &text("{["),
                &item(
                    world,
                    &value,
                    &slice(world, Val::None, Val::Int(1), Val::None).await?,
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.admin._lost_and_found:_is_path`
fn is_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_1 = Val::Bool(
                contains(
                    world,
                    &text("/~"),
                    &item(
                        world,
                        &value,
                        &slice(world, Val::None, Val::Int(1), Val::None).await?,
                    )
                    .await?,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    (ordered(
                        world,
                        &call(world, "builtins:len", Args::new([value.clone()])).await?,
                        &Val::Int(1),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                        && (equal(world, &item(world, &value, &Val::Int(1)).await?, &text(":"))
                            .await?),
                )
            }
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:_is_url`
fn is_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(Val::Bool(contains(world, &value, &text("://")).await?))
    })
}

/// `persistence.sqlite.admin._lost_and_found:_blank_or`
fn blank_or(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rule = locals.shared("rule");
        Ok(world.closure(
            "persistence.sqlite.admin._lost_and_found:_blank_or.<locals>.<lambda>",
            &[],
            blank_or_lambda,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[("rule", &rule)],
        ))
    })
}

/// `persistence.sqlite.admin._lost_and_found:_blank_or.<locals>.<lambda>`
fn blank_or_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let rule = locals.shared("rule");
        Ok({
            let first_1 = Val::Bool(equal(world, &value, &text("")).await?);
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(&rule.get(), "__call__", Args::new([value.clone()]))
                    .await?
            }
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:<lambda>:474`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .look_up("persistence.sqlite.admin._lost_and_found:_SESSION_KEY_PATTERN")
                        .await?,
                    "match",
                    Args::new([value.clone()]),
                )
                .await?]),
        )
        .await?)
    })
}

/// `persistence.sqlite.admin._lost_and_found:<lambda>:477`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "re:fullmatch",
                Args::new([text("[a-z0-9][a-z0-9._-]*"), value.clone()]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `persistence.sqlite.admin._lost_and_found:<lambda>:478`
fn lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("persistence.sqlite.admin._lost_and_found:_TITLE_SOURCES")
                    .await?,
                &value,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.admin._lost_and_found:<lambda>:479`
fn lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("persistence.sqlite.admin._lost_and_found:_HANDOFF_STATES")
                    .await?,
                &value,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.admin._lost_and_found:<lambda>:481`
fn lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "re:fullmatch",
                Args::new([text("[0-9a-f]{64}"), value.clone()]),
            )
            .await?]),
        )
        .await?)
    })
}

/// `persistence.sqlite.admin._lost_and_found:_text_shape_holds`
fn text_shape_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let name = locals.take("name");
        let value = locals.take("value");
        let rule = world
            .call(
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.admin._lost_and_found:_TEXT_SHAPE_RULES")
                            .await?,
                        "get",
                        Args::new([kind.clone(), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([name.clone()]),
            )
            .await?;
        Ok(if world.is_true(&rule).await? {
            world
                .call(&rule, "__call__", Args::new([value.clone()]))
                .await?
        } else {
            Val::Bool(true)
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:_cell_fits`
fn cell_fits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let name = locals.take("name");
        let value = locals.take("value");
        let dest_types = locals.take("dest_types");
        if value.is_none() {
            return Ok(Val::Bool(true));
        }
        if (contains(
            world,
            &item(
                world,
                &world
                    .look_up("persistence.sqlite.admin._lost_and_found:_LAYOUT_SENTINELS")
                    .await?,
                &kind,
            )
            .await?,
            &name,
        )
        .await?)
            && !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._lost_and_found:_sentinel_holds",
                        Args::new([name.clone(), value.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let declared = world
            .call(&dest_types, "get", Args::new([name.clone()]))
            .await?;
        if declared.is_none() {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.admin._lost_and_found:_type_conflicts",
                    Args::new([value.clone(), declared.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_1 = Val::Bool(
                !(world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?),
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite.admin._lost_and_found:_text_shape_holds",
                    Args::new([kind.clone(), name.clone(), value.clone()]),
                )
                .await?
            }
        })
    })
}

/// `persistence.sqlite.admin._lost_and_found:_row_invariants_hold`
fn row_invariants_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let layout = locals.take("layout");
        let rows = locals.take("rows");
        if !equal(world, &kind, &text("sessions")).await? {
            return Ok(Val::Bool(true));
        }
        let positions = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([layout.clone()])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let index = part_4;
                let name = part_5;
                new_1.put(name.clone(), index.clone());
            }
            new_1.done()
        };
        let error_at = world
            .call(&positions, "get", Args::new([text("handoff_error")]))
            .await?;
        let state_at = world
            .call(&positions, "get", Args::new([text("handoff_state")]))
            .await?;
        if error_at.is_none() || state_at.is_none() {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool({
            let mut found_6 = true;
            let mut each_8 = Each::of(world, &rows).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let row = thing_9;
                if !((item(world, &row, &error_at).await?.is_none())
                    || (!item(world, &row, &state_at).await?.is_none()))
                {
                    found_6 = false;
                    break 'search_7;
                }
            }
            found_6
        }))
    })
}

/// `persistence.sqlite.admin._lost_and_found:LayoutEvidence.__init__`
fn layout_evidence_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kind = locals.take("kind");
        world.set(&this, "kind", kind.clone()).await?;
        world
            .set(
                &this,
                "widths",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        world.set(&this, "by_position", list(vec![])).await?;
        world
            .set(&this, "rows_by_width", NewDict::default().done())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._lost_and_found:LayoutEvidence.add`
fn layout_evidence_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cells = locals.take("cells");
        world
            .call(
                &world.get(&this, "widths").await?,
                "add",
                Args::new([call(world, "builtins:len", Args::new([cells.clone()])).await?]),
            )
            .await?;
        while ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "by_position").await?]),
            )
            .await?,
            &call(world, "builtins:len", Args::new([cells.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            world
                .call(
                    &world.get(&this, "by_position").await?,
                    "append",
                    Args::new([call(world, "builtins:set", Args::default()).await?]),
                )
                .await?;
        }
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([cells.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let index = part_3;
            let value = part_4;
            if !value.is_none()
                && (ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([
                            item(world, &world.get(&this, "by_position").await?, &index).await?
                        ]),
                    )
                    .await?,
                    &world
                        .look_up("persistence.sqlite.admin._lost_and_found:_SAMPLE_CAP")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                world
                    .call(
                        &item(world, &world.get(&this, "by_position").await?, &index).await?,
                        "add",
                        Args::new([value.clone()]),
                    )
                    .await?;
            }
        }
        if equal(world, &world.get(&this, "kind").await?, &text("sessions")).await? {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "rows_by_width").await?,
                            "setdefault",
                            Args::new([
                                call(world, "builtins:len", Args::new([cells.clone()])).await?,
                                list(vec![]),
                            ]),
                        )
                        .await?,
                    "append",
                    Args::new([cells.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._lost_and_found:infer_physical_layouts`
fn infer_physical_layouts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let evidence = locals.shared("evidence");
        let dest_types = locals.shared("dest_types");
        let kind = Shared::of(world.get(&evidence.get(), "kind").await?);
        if (!contains(
            world,
            &world
                .look_up("persistence.sqlite.admin._lost_and_found:SCHEMA_HISTORY")
                .await?,
            &kind.get(),
        )
        .await?)
            || !(world
                .is_true(&world.get(&evidence.get(), "widths").await?)
                .await?)
        {
            return Ok(NewDict::default().done());
        }
        let by_position = Shared::of(world.get(&evidence.get(), "by_position").await?);
        let verdicts = Shared::of(NewDict::default().done());
        let fits = Shared::of(world.closure(
            "persistence.sqlite.admin._lost_and_found:infer_physical_layouts.<locals>.fits",
            &[],
            infer_physical_layouts_fits,
            vec![
                Param {
                    name: "name",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "value",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("dest_types", &dest_types),
                ("kind", &kind),
                ("verdicts", &verdicts),
            ],
        ));
        let invariant_verdicts = Shared::of(NewDict::default().done());
        let invariants_hold = Shared::of(world.closure("persistence.sqlite.admin._lost_and_found:infer_physical_layouts.<locals>.invariants_hold", &[], infer_physical_layouts_invariants_hold, vec![Param { name: "layout", kind: "", default: None }], &[("evidence", &evidence), ("invariant_verdicts", &invariant_verdicts), ("kind", &kind)]));
        let accept = world.closure(
            "persistence.sqlite.admin._lost_and_found:infer_physical_layouts.<locals>.accept",
            &[],
            infer_physical_layouts_accept,
            vec![
                Param {
                    name: "layout",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "first_new",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("by_position", &by_position),
                ("fits", &fits),
                ("invariants_hold", &invariants_hold),
            ],
        );
        let survivors_by_width = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.get(&evidence.get(), "widths").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let w = thing_3;
                new_1.put(w.clone(), list(vec![]));
            }
            new_1.done()
        };
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.admin._lost_and_found:reachable_physical_layouts",
                Args::new([kind.get(), accept.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let layout = thing_5;
            let bucket = world
                .call(
                    &survivors_by_width,
                    "get",
                    Args::new([call(world, "builtins:len", Args::new([layout.clone()])).await?]),
                )
                .await?;
            if !bucket.is_none() && (!contains(world, &bucket, &layout).await?) {
                world
                    .call(&bucket, "append", Args::new([layout.clone()]))
                    .await?;
            }
        }
        let result = NewDict::default().done();
        let mut index = Val::None;
        let mut names = Val::None;
        let mut each_6 = Each::of(
            world,
            &world
                .call(&survivors_by_width, "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let width = part_8;
            let survivors = part_9;
            if !world.is_true(&survivors).await? {
                continue;
            }
            let consensus = list(vec![]);
            let mut each_10 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([width.clone()])).await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                index = thing_11;
                names = set(world, {
                    let mut all_12 = Vec::new();
                    let mut each_13 = Each::of(world, &survivors).await?;
                    while let Some(thing_14) = each_13.next(world).await? {
                        let layout_2 = thing_14;
                        all_12.push(item(world, &layout_2, &index).await?);
                    }
                    all_12
                })
                .await?;
                world
                    .call(
                        &consensus,
                        "append",
                        Args::new([
                            if equal(
                                world,
                                &call(world, "builtins:len", Args::new([names.clone()])).await?,
                                &Val::Int(1),
                            )
                            .await?
                            {
                                world.call(&names, "pop", Args::default()).await?
                            } else {
                                Val::None
                            },
                        ]),
                    )
                    .await?;
            }
            put_item(world, &result, &width, consensus.clone()).await?;
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:infer_physical_layouts.<locals>.fits`
fn infer_physical_layouts_fits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let value = locals.take("value");
        let dest_types = locals.shared("dest_types");
        let kind = locals.shared("kind");
        let verdicts = locals.shared("verdicts");
        let key = Val::tuple([name.clone(), value.clone()]);
        let mut verdict = world
            .call(&verdicts.get(), "get", Args::new([key.clone()]))
            .await?;
        if verdict.is_none() {
            let value_1 = call(
                world,
                "persistence.sqlite.admin._lost_and_found:_cell_fits",
                Args::new([kind.get(), name.clone(), value.clone(), dest_types.get()]),
            )
            .await?;
            verdict = value_1.clone();
            let new_2 = value_1.clone();
            put_item(world, &verdicts.get(), &key, new_2).await?;
        }
        Ok(verdict.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:infer_physical_layouts.<locals>.invariants_hold`
fn infer_physical_layouts_invariants_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let layout = locals.take("layout");
        let evidence = locals.shared("evidence");
        let invariant_verdicts = locals.shared("invariant_verdicts");
        let kind = locals.shared("kind");
        let same_width = world
            .call(
                &world.get(&evidence.get(), "rows_by_width").await?,
                "get",
                Args::new([call(world, "builtins:len", Args::new([layout.clone()])).await?]),
            )
            .await?;
        if !world.is_true(&same_width).await? {
            return Ok(Val::Bool(true));
        }
        let positions = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([layout.clone()])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let index = part_4;
                let name = part_5;
                new_1.put(name.clone(), index.clone());
            }
            new_1.done()
        };
        let key = Val::tuple([
            call(world, "builtins:len", Args::new([layout.clone()])).await?,
            world
                .call(&positions, "get", Args::new([text("handoff_error")]))
                .await?,
            world
                .call(&positions, "get", Args::new([text("handoff_state")]))
                .await?,
        ]);
        let mut verdict = world
            .call(&invariant_verdicts.get(), "get", Args::new([key.clone()]))
            .await?;
        if verdict.is_none() {
            let value_6 = call(
                world,
                "persistence.sqlite.admin._lost_and_found:_row_invariants_hold",
                Args::new([kind.get(), layout.clone(), same_width.clone()]),
            )
            .await?;
            verdict = value_6.clone();
            let new_7 = value_6.clone();
            put_item(world, &invariant_verdicts.get(), &key, new_7).await?;
        }
        Ok(verdict.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:infer_physical_layouts.<locals>.accept`
fn infer_physical_layouts_accept(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let layout = locals.take("layout");
        let first_new = locals.take("first_new");
        let by_position = locals.shared("by_position");
        let fits = locals.shared("fits");
        let invariants_hold = locals.shared("invariants_hold");
        let mut value = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    first_new.clone(),
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            call(world, "builtins:len", Args::new([layout.clone()])).await?,
                            call(world, "builtins:len", Args::new([by_position.get()])).await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let index = thing_2;
            let name = item(world, &layout, &index).await?;
            let mut each_3 =
                Each::of(world, &item(world, &by_position.get(), &index).await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                value = thing_4;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &fits.get(),
                                "__call__",
                                Args::new([name.clone(), value.clone()]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Val::Bool(false));
                }
            }
        }
        world
            .call(
                &invariants_hold.get(),
                "__call__",
                Args::new([layout.clone()]),
            )
            .await
    })
}

/// `persistence.sqlite.admin._lost_and_found:_insert_named_row`
fn insert_named_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dest = locals.take("dest");
        let table = locals.take("table");
        let layout = locals.take("layout");
        let cells = locals.take("cells");
        let dest_columns = locals.take("dest_columns");
        let notnull_substitutes = locals.take("notnull_substitutes");
        let overrides = locals.take("overrides");
        let dest_index = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([dest_columns.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let index_2 = part_4;
                let name_2 = part_5;
                new_1.put(name_2.clone(), index_2.clone());
            }
            new_1.done()
        };
        let mapped = NewDict::default().done();
        let mut index = Val::None;
        let mut each_6 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([layout.clone(), cells.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let name = part_8;
            let mut value = part_9;
            if name.is_none() {
                continue;
            }
            index = world
                .call(&dest_index, "get", Args::new([name.clone()]))
                .await?;
            if index.is_none() {
                continue;
            }
            if value.is_none() && (contains(world, &notnull_substitutes, &index).await?) {
                value = item(world, &notnull_substitutes, &index).await?;
            }
            put_item(world, &mapped, &name, value.clone()).await?;
        }
        let mut each_10 = Each::of(
            world,
            &world
                .call(&notnull_substitutes, "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let [part_12, part_13] = unpack(world, &thing_11).await?;
            index = part_12;
            let substitute = part_13;
            world
                .call(
                    &mapped,
                    "setdefault",
                    Args::new([
                        item(world, &dest_columns, &index).await?,
                        substitute.clone(),
                    ]),
                )
                .await?;
        }
        world
            .call(
                &mapped,
                "update",
                Args::new([{
                    let first_14 = overrides.clone();
                    if world.is_true(&first_14).await? {
                        first_14
                    } else {
                        NewDict::default().done()
                    }
                }]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.admin._lost_and_found:_execute_insert",
            Args::new([
                dest.clone(),
                table.clone(),
                call(world, "builtins:list", Args::new([mapped.clone()])).await?,
                call(
                    world,
                    "builtins:list",
                    Args::new([world.call(&mapped, "values", Args::default()).await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._lost_and_found:_execute_insert`
fn execute_insert(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dest = locals.take("dest");
        let table = locals.take("table");
        let columns = locals.take("columns");
        let values = locals.take("values");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.admin._lost_and_found:_quoted_columns",
                Args::new([columns.clone()]),
            )
            .await?,
        )
        .await?;
        let quoted = part_1;
        let placeholders = part_2;
        let cursor = world
            .call(
                &dest,
                "execute",
                Args::new([
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str("INSERT OR IGNORE INTO \"");
                        shown_3 += &shown(world, &table, ' ', "").await?;
                        shown_3.push_str("\" (");
                        shown_3 += &shown(world, &quoted, ' ', "").await?;
                        shown_3.push_str(") VALUES (");
                        shown_3 += &shown(world, &placeholders, ' ', "").await?;
                        shown_3.push_str(")");
                        Val::from(shown_3)
                    },
                    values.clone(),
                ]),
            )
            .await?;
        Ok(Val::Bool(
            equal(world, &world.get(&cursor, "rowcount").await?, &Val::Int(1)).await?,
        ))
    })
}

/// `persistence.sqlite.admin._lost_and_found:_copy_direct_tables`
fn copy_direct_tables(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lf_conn = locals.take("lf_conn");
        let dest = locals.take("dest");
        let copied = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.extend(
                    world
                        .items(
                            &world
                                .look_up(
                                    "persistence.sqlite.admin._lost_and_found:_CANONICAL_TABLES",
                                )
                                .await?,
                        )
                        .await?,
                );
                all_3.extend(
                    world
                        .items(
                            &world
                                .look_up(
                                    "persistence.sqlite.admin._lost_and_found:_AUXILIARY_TABLES",
                                )
                                .await?,
                        )
                        .await?,
                );
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let table = thing_2;
            let source_columns = call(
                world,
                "persistence.sqlite.admin._lost_and_found:_table_columns",
                Args::new([lf_conn.clone(), table.clone()]),
            )
            .await?;
            if !world.is_true(&source_columns).await? {
                continue;
            }
            let mut dest_columns = call(
                world,
                "persistence.sqlite.admin._lost_and_found:_table_columns",
                Args::new([dest.clone(), table.clone()]),
            )
            .await?;
            if !world.is_true(&dest_columns).await?
                && (contains(
                    world,
                    &world
                        .look_up(
                            "persistence.sqlite.admin._lost_and_found:_AUXILIARY_TABLE_SCHEMAS",
                        )
                        .await?,
                    &table,
                )
                .await?)
            {
                world.call(&item(world, &world.look_up("persistence.sqlite.admin._lost_and_found:_AUXILIARY_TABLE_SCHEMAS").await?, &table).await?, "__call__", Args::new([dest.clone()])).await?;
                dest_columns = call(
                    world,
                    "persistence.sqlite.admin._lost_and_found:_table_columns",
                    Args::new([dest.clone(), table.clone()]),
                )
                .await?;
            }
            let columns = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &dest_columns).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let c = thing_6;
                    if !(contains(world, &source_columns, &c).await?) {
                        continue;
                    }
                    all_4.push(c.clone());
                }
                all_4
            });
            if !world.is_true(&columns).await? {
                continue;
            }
            let [part_7, part_8] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._lost_and_found:_quoted_columns",
                    Args::new([columns.clone()]),
                )
                .await?,
            )
            .await?;
            let quoted = part_7;
            let placeholders = part_8;
            let rows = world
                .call(
                    &world
                        .call(
                            &lf_conn,
                            "execute",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("SELECT ");
                                shown_9 += &shown(world, &quoted, ' ', "").await?;
                                shown_9.push_str(" FROM \"");
                                shown_9 += &shown(world, &table, ' ', "").await?;
                                shown_9.push_str("\"");
                                Val::from(shown_9)
                            }]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&rows).await? {
                put_item(world, &copied, &table, Val::Int(0)).await?;
                continue;
            }
            let before = call(
                world,
                "persistence.sqlite.admin._lost_and_found:_count_rows",
                Args::new([dest.clone(), table.clone()]),
            )
            .await?;
            world
                .call(
                    &dest,
                    "executemany",
                    Args::new([
                        {
                            let mut shown_10 = String::new();
                            shown_10.push_str("INSERT OR IGNORE INTO \"");
                            shown_10 += &shown(world, &table, ' ', "").await?;
                            shown_10.push_str("\" (");
                            shown_10 += &shown(world, &quoted, ' ', "").await?;
                            shown_10.push_str(") VALUES (");
                            shown_10 += &shown(world, &placeholders, ' ', "").await?;
                            shown_10.push_str(")");
                            Val::from(shown_10)
                        },
                        rows.clone(),
                    ]),
                )
                .await?;
            put_item(
                world,
                &copied,
                &table,
                op(
                    world,
                    Op::Sub,
                    &call(
                        world,
                        "persistence.sqlite.admin._lost_and_found:_count_rows",
                        Args::new([dest.clone(), table.clone()]),
                    )
                    .await?,
                    &before,
                )
                .await?,
            )
            .await?;
        }
        Ok(copied.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:map_lost_and_found_rows`
fn map_lost_and_found_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lf_conn = locals.shared("lf_conn");
        let dest = locals.take("dest");
        let report = {
            let new_1 = NewDict::default();
            new_1.put(text("direct_table_rows"), NewDict::default().done());
            new_1.put(text("mapped"), {
                let new_2 = NewDict::default();
                new_2.put(text("sessions"), Val::Int(0));
                new_2.put(text("messages"), Val::Int(0));
                new_2.put(text("session_model_usage"), Val::Int(0));
                new_2.done()
            });
            new_1.put(text("legacy_minimal_sessions"), Val::Int(0));
            new_1.put(text("mapped_by_layout"), Val::Int(0));
            new_1.put(text("unrecognized_layout_rows"), Val::Int(0));
            new_1.put(
                text("unrecognized_layout_widths"),
                NewDict::default().done(),
            );
            new_1.put(text("inferred_layouts"), NewDict::default().done());
            new_1.put(text("unmapped_rows"), Val::Int(0));
            new_1.put(text("insert_conflicts"), Val::Int(0));
            new_1.put(text("lost_and_found_tables"), list(vec![]));
            new_1.done()
        };
        let scope_3 = call(
            world,
            "persistence.sqlite.admin._lost_and_found:_immediate_transaction",
            Args::new([dest.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
put_item(world, &report, &text("direct_table_rows"), call(world, "persistence.sqlite.admin._lost_and_found:_copy_direct_tables", Args::new([lf_conn.get(), dest.clone()])).await?).await?;
let targets = NewDict::default().done();
let mut columns = Val::None;
let mut defaults = Val::None;
let mut name = Val::None;
let mut each_5 = Each::of(world, &Val::tuple([Val::tuple([text("sessions"), Val::tuple([text("id"), text("source")])]), Val::tuple([text("messages"), Val::tuple([text("session_id"), text("role")])]), Val::tuple([text("session_model_usage"), Val::tuple([text("session_id"), text("model")])])])).await?;
while let Some(thing_6) = each_5.next(world).await? {
let [part_7, part_8] = unpack(world, &thing_6).await?;
let kind_name = part_7;
let protected = part_8;
columns = call(world, "persistence.sqlite.admin._lost_and_found:_table_columns", Args::new([dest.clone(), kind_name.clone()])).await?;
defaults = call(world, "persistence.sqlite.admin._lost_and_found:_notnull_defaults", Args::new([dest.clone(), kind_name.clone()])).await?;
let mut each_9 = Each::of(world, &protected).await?;
while let Some(thing_10) = each_9.next(world).await? {
name = thing_10;
world.call(&defaults, "pop", Args::new([world.call(&columns, "index", Args::new([name.clone()])).await?, Val::None])).await?;
}
put_item(world, &targets, &kind_name, Val::tuple([columns.clone(), defaults.clone()])).await?;
}
let dest_types = { let new_11 = NewDict::default();
let mut each_12 = Each::of(world, &targets).await?;
while let Some(thing_13) = each_12.next(world).await? {
let table = thing_13;
new_11.put(table.clone(), call(world, "persistence.sqlite.admin._lost_and_found:_declared_types", Args::new([dest.clone(), table.clone()])).await?);
}
new_11.done() };
let lf_tables = Shared::of(list({ let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &world.call(&lf_conn.get(), "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'lost_and_found%'")])).await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
let row = thing_16;
all_14.push(call(world, "builtins:str", Args::new([item(world, &row, &Val::Int(0)).await?])).await?);
}
all_14 }));
put_item(world, &report, &text("lost_and_found_tables"), lf_tables.get()).await?;
let records = world.closure("persistence.sqlite.admin._lost_and_found:map_lost_and_found_rows.<locals>.records", &["steps"], map_lost_and_found_rows_records, vec![], &[("lf_conn", &lf_conn), ("lf_tables", &lf_tables)]);
let evidence = { let new_17 = NewDict::default();
let mut each_18 = Each::of(world, &targets).await?;
while let Some(thing_19) = each_18.next(world).await? {
let kind_2 = thing_19;
new_17.put(kind_2.clone(), call(world, "persistence.sqlite.admin._lost_and_found:LayoutEvidence", Args::new([kind_2.clone()])).await?);
}
new_17.done() };
let mut kind = Val::None;
let mut cells = Val::None;
let mut each_20 = Each::of(world, &world.call(&records, "__call__", Args::default()).await?).await?;
while let Some(thing_21) = each_20.next(world).await? {
let [part_22, part_23, part_24, part_25] = unpack(world, &thing_21).await?;
kind = part_22;
let mut _unused = part_23;
_unused = part_24;
cells = part_25;
if kind.is_none() {
let own_26 = report.clone();
let index_27 = text("unmapped_rows");
let new = change(world, Op::Add, &item(world, &own_26, &index_27).await?, &Val::Int(1)).await?;
put_item(world, &own_26, &index_27, new).await?;
}
else {
world.call(&item(world, &evidence, &kind).await?, "add", Args::new([cells.clone()])).await?;
}
}
let layouts = { let new_28 = NewDict::default();
let mut each_29 = Each::of(world, &targets).await?;
while let Some(thing_30) = each_29.next(world).await? {
let kind_2 = thing_30;
new_28.put(kind_2.clone(), call(world, "persistence.sqlite.admin._lost_and_found:infer_physical_layouts", Args::new([item(world, &evidence, &kind_2).await?, item(world, &dest_types, &kind_2).await?])).await?);
}
new_28.done() };
put_item(world, &report, &text("inferred_layouts"), { let new_31 = NewDict::default();
let mut each_32 = Each::of(world, &world.call(&layouts, "items", Args::default()).await?).await?;
while let Some(thing_33) = each_32.next(world).await? {
let [part_34, part_35] = unpack(world, &thing_33).await?;
let kind_2 = part_34;
let by_width = part_35;
if !world.is_true(&by_width).await? { continue; }
new_31.put(kind_2.clone(), { let new_36 = NewDict::default();
let mut each_37 = Each::of(world, &world.call(&by_width, "items", Args::default()).await?).await?;
while let Some(thing_38) = each_37.next(world).await? {
let [part_39, part_40] = unpack(world, &thing_38).await?;
let width = part_39;
let layout_2 = part_40;
new_36.put(call(world, "builtins:str", Args::new([width.clone()])).await?, call(world, "builtins:list", Args::new([layout_2.clone()])).await?);
}
new_36.done() });
}
new_31.done() }).await?;
let mut widths = Val::None;
let mut inserted = Val::None;
let mut row_values = Val::None;
let mut values = Val::None;
let mut each_41 = Each::of(world, &world.call(&records, "__call__", Args::default()).await?).await?;
while let Some(thing_42) = each_41.next(world).await? {
let [part_43, part_44, part_45, part_46] = unpack(world, &thing_42).await?;
kind = part_43;
let lf_rowid = part_44;
let nfield = part_45;
cells = part_46;
if kind.is_none() {
continue;
}
let [part_47, part_48] = unpack(world, &item(world, &targets, &kind).await?).await?;
columns = part_47;
defaults = part_48;
let layout = world.call(&item(world, &layouts, &kind).await?, "get", Args::new([call(world, "builtins:len", Args::new([cells.clone()])).await?])).await?;
let legacy_minimal = Val::Bool((equal(world, &kind, &text("sessions")).await?) && (equal(world, &nfield, &world.look_up("persistence.sqlite.admin._lost_and_found:SESSIONS_LEGACY_MINIMAL_NFIELD").await?).await?));
if layout.is_none() && !world.is_true(&legacy_minimal).await? {
let own_49 = report.clone();
let index_50 = text("unrecognized_layout_rows");
let new = change(world, Op::Add, &item(world, &own_49, &index_50).await?, &Val::Int(1)).await?;
put_item(world, &own_49, &index_50, new).await?;
widths = world.call(&item(world, &report, &text("unrecognized_layout_widths")).await?, "setdefault", Args::new([kind.clone(), list(vec![])])).await?;
if !contains(world, &widths, &call(world, "builtins:len", Args::new([cells.clone()])).await?).await? {
world.call(&widths, "append", Args::new([call(world, "builtins:len", Args::new([cells.clone()])).await?])).await?;
}
}
let mut done_51 = block(async {
if !layout.is_none() {
inserted = call(world, "persistence.sqlite.admin._lost_and_found:_insert_named_row", Args::new([dest.clone(), kind.clone(), layout.clone(), cells.clone(), columns.clone(), defaults.clone(), if equal(world, &kind, &text("messages")).await? { { let new_52 = NewDict::default();
new_52.put(text("id"), lf_rowid.clone());
new_52.done() } } else { Val::None }])).await?;
let own_53 = report.clone();
let index_54 = text("mapped_by_layout");
let new = change(world, Op::Add, &item(world, &own_53, &index_54).await?, &call(world, "builtins:int", Args::new([inserted.clone()])).await?).await?;
put_item(world, &own_53, &index_54, new).await?;
} else if world.is_true(&legacy_minimal).await? {
row_values = Val::tuple([item(world, &cells, &Val::Int(0)).await?, if world.is_true(&call(world, "persistence.sqlite.admin._lost_and_found:_looks_like_source", Args::new([item(world, &cells, &Val::Int(1)).await?])).await?).await? { item(world, &cells, &Val::Int(1)).await? } else { text("recovered") }, call(world, "persistence.sqlite.admin._lost_and_found:_heuristic_started_at", Args::new([cells.clone()])).await?, { let mut shown_55 = String::new();
shown_55 += &shown(world, &world.look_up("persistence.sqlite.admin._lost_and_found:STUB_TITLE_PREFIX").await?, ' ', "").await?;
shown_55.push_str("] legacy session row (layout unknown)");
Val::from(shown_55) }]);
inserted = Val::Bool(equal(world, &world.get(&world.call(&dest, "execute", Args::new([text("INSERT OR IGNORE INTO sessions (id, source, started_at, title) VALUES (?, ?, ?, ?)"), row_values.clone()])).await?, "rowcount").await?, &Val::Int(1)).await?);
let own_56 = report.clone();
let index_57 = text("legacy_minimal_sessions");
let new = change(world, Op::Add, &item(world, &own_56, &index_57).await?, &call(world, "builtins:int", Args::new([inserted.clone()])).await?).await?;
put_item(world, &own_56, &index_57, new).await?;
}
else {
values = call(world, "builtins:list", Args::new([item(world, &cells, &slice(world, Val::None, call(world, "builtins:len", Args::new([columns.clone()])).await?, Val::None).await?).await?])).await?;
if equal(world, &kind, &text("messages")).await? {
put_item(world, &values, &Val::Int(0), lf_rowid.clone()).await?;
} else if equal(world, &kind, &text("sessions")).await? {
let [part_58, part_59] = unpack(world, &call(world, "persistence.sqlite.admin._lost_and_found:_sessions_prefix_columns", Args::new([columns.clone(), defaults.clone(), cells.clone()])).await?).await?;
columns = part_58;
defaults = part_59;
}
inserted = call(world, "persistence.sqlite.admin._lost_and_found:_insert_prefix_row", Args::new([dest.clone(), kind.clone(), columns.clone(), values.clone(), defaults.clone()])).await?;
}
Ok(Flow::Next)
}).await;
if let Err(error_60) = &done_51 {
let error_60 = error_60.clone();
if takes(world, &error_60, &world.look_up("sqlite3:DatabaseError").await?).await? {
done_51 = block(async {
let own_61 = report.clone();
let index_62 = text("unmapped_rows");
let new = change(world, Op::Add, &item(world, &own_61, &index_62).await?, &Val::Int(1)).await?;
put_item(world, &own_61, &index_62, new).await?;
return Ok(Flow::Continue);
}).await;
}
}
match done_51? {
Flow::Continue => continue,
Flow::Next | Flow::Return(_) | Flow::Break => {}
}
if world.is_true(&inserted).await? {
let own_63 = item(world, &report, &text("mapped")).await?;
let index_64 = kind.clone();
let new = change(world, Op::Add, &item(world, &own_63, &index_64).await?, &Val::Int(1)).await?;
put_item(world, &own_63, &index_64, new).await?;
}
else {
let own_65 = report.clone();
let index_66 = text("insert_conflicts");
let new = change(world, Op::Add, &item(world, &own_65, &index_66).await?, &Val::Int(1)).await?;
put_item(world, &own_65, &index_66, new).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_3, done_4).await?;
        Ok(report.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:map_lost_and_found_rows.<locals>.records`
fn map_lost_and_found_rows_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lf_conn = locals.shared("lf_conn");
        let lf_tables = locals.shared("lf_tables");
        let mut row = Val::None;
        let mut nfield = Val::None;
        let mut cells = Val::None;
        let mut each_1 = Each::of(world, &lf_tables.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let lf_table = thing_2;
            if !equal(
                world,
                &item(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.admin._lost_and_found:_table_columns",
                        Args::new([lf_conn.get(), lf_table.clone()]),
                    )
                    .await?,
                    &slice(world, Val::None, Val::Int(3), Val::None).await?,
                )
                .await?,
                &list(vec![text("rootpgno"), text("pgno"), text("nfield")]),
            )
            .await?
            {
                continue;
            }
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &lf_conn.get(),
                        "execute",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("SELECT * FROM \"");
                            shown_5 += &shown(world, &lf_table, ' ', "").await?;
                            shown_5.push_str("\"");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                row = thing_4;
                let mut done_6 = block(async {
                    nfield = if !item(world, &row, &Val::Int(2)).await?.is_none() {
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &Val::Int(2)).await?]),
                        )
                        .await?
                    } else {
                        Val::Int(0)
                    };
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(
                        world,
                        &error_7,
                        &Val::tuple([
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        done_6 = block(async {
                            locals
                                .give(Val::tuple([
                                    Val::None,
                                    Val::None,
                                    Val::Int(0),
                                    Val::tuple([]),
                                ]))
                                .await?;
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_6? {
                    Flow::Continue => continue,
                    Flow::Next | Flow::Return(_) | Flow::Break => {}
                }
                cells = call(
                    world,
                    "builtins:tuple",
                    Args::new([item(
                        world,
                        &row,
                        &slice(
                            world,
                            Val::Int(4),
                            op(
                                world,
                                Op::Add,
                                &Val::Int(4),
                                &call(
                                    world,
                                    "builtins:max",
                                    Args::new([nfield.clone(), Val::Int(0)]),
                                )
                                .await?,
                            )
                            .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?;
                locals
                    .give(Val::tuple([
                        call(
                            world,
                            "persistence.sqlite.admin._lost_and_found:classify_lost_and_found_row",
                            Args::new([nfield.clone(), cells.clone()]),
                        )
                        .await?,
                        item(world, &row, &Val::Int(3)).await?,
                        nfield.clone(),
                        cells.clone(),
                    ]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._lost_and_found:stub_missing_parent_sessions`
fn stub_missing_parent_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dest = locals.take("dest");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("sessions_stubbed"), Val::Int(0));
            new_1.put(text("messages_retained"), Val::Int(0));
            new_1.put(text("usage_rows_retained"), Val::Int(0));
            new_1.done()
        };
        let scope_2 = call(
            world,
            "persistence.sqlite.admin._lost_and_found:_immediate_transaction",
            Args::new([dest.clone()]),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
let orphan_ids = NewDict::default().done();
let mut session_id = Val::None;
let mut each_4 = Each::of(world, &world.call(&dest, "execute", Args::new([text("SELECT m.session_id, MIN(m.timestamp), COUNT(*) FROM messages AS m WHERE m.session_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.id = m.session_id) GROUP BY m.session_id")])).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
session_id = part_6;
let first_ts = part_7;
let count = part_8;
let new_10 = { let new_9 = NewDict::default();
new_9.put(text("started_at"), if !first_ts.is_none() { call(world, "builtins:float", Args::new([first_ts.clone()])).await? } else { Val::Float(0.0) });
new_9.put(text("message_count"), call(world, "builtins:int", Args::new([count.clone()])).await?);
new_9.done() };
put_item(world, &orphan_ids, &call(world, "builtins:str", Args::new([session_id.clone()])).await?, new_10).await?;
}
let mut each_11 = Each::of(world, &world.call(&dest, "execute", Args::new([text("SELECT DISTINCT u.session_id FROM session_model_usage AS u WHERE u.session_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.id = u.session_id)")])).await?).await?;
while let Some(thing_12) = each_11.next(world).await? {
let [part_13] = unpack(world, &thing_12).await?;
session_id = part_13;
world.call(&orphan_ids, "setdefault", Args::new([call(world, "builtins:str", Args::new([session_id.clone()])).await?, { let new_14 = NewDict::default();
new_14.put(text("started_at"), Val::Float(0.0));
new_14.put(text("message_count"), Val::Int(0));
new_14.done() }])).await?;
}
let titles = call(world, "persistence.sqlite.admin._lost_and_found:_placeholder_titles", Args::new([dest.clone(), world.look_up("persistence.sqlite.admin._lost_and_found:_STUB_TITLE_LABEL").await?])).await?;
let mut each_15 = Each::of(world, &call(world, "builtins:sorted", Args::new([world.call(&orphan_ids, "items", Args::default()).await?])).await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
let [part_17, part_18] = unpack(world, &thing_16).await?;
session_id = part_17;
let info = part_18;
let title = call(world, "builtins:next", Args::new([titles.clone()])).await?;
world.call(&dest, "execute", Args::new([text("INSERT INTO sessions (id, source, started_at, title, message_count) VALUES (?, 'recovered', ?, ?, ?)"), Val::tuple([session_id.clone(), item(world, &info, &text("started_at")).await?, title.clone(), item(world, &info, &text("message_count")).await?])])).await?;
let own_19 = result.clone();
let index_20 = text("sessions_stubbed");
let new = change(world, Op::Add, &item(world, &own_19, &index_20).await?, &Val::Int(1)).await?;
put_item(world, &own_19, &index_20, new).await?;
let own_21 = result.clone();
let index_22 = text("messages_retained");
let new = change(world, Op::Add, &item(world, &own_21, &index_22).await?, &item(world, &info, &text("message_count")).await?).await?;
put_item(world, &own_21, &index_22, new).await?;
}
put_item(world, &result, &text("usage_rows_retained"), call(world, "builtins:int", Args::new([item(world, &world.call(&world.call(&dest, "execute", Args::new([text("SELECT COUNT(*) FROM session_model_usage")])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?).await?;
world.call(&dest, "execute", Args::new([text("UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sessions AS p WHERE p.id = sessions.parent_session_id)")])).await?;
world.call(&dest, "execute", Args::new([text("UPDATE sessions SET system_prompt_hash = NULL WHERE system_prompt_hash IS NOT NULL AND NOT EXISTS (SELECT 1 FROM system_prompts WHERE system_prompts.hash = sessions.system_prompt_hash)")])).await?;
world.call(&dest, "execute", Args::new([{ let mut shown_23 = String::new();
shown_23.push_str("UPDATE sessions SET tool_names = NULL WHERE ");
shown_23 += &shown(world, &world.look_up("persistence.sqlite.admin._lost_and_found:_DANGLING_TOOL_PIN").await?, ' ', "").await?;
Val::from(shown_23) }])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_2, done_3).await?;
        Ok(result.clone())
    })
}

/// `persistence.sqlite.admin._lost_and_found:rebuild_fts_indexes`
fn rebuild_fts_indexes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dest = locals.take("dest");
        let results = NewDict::default().done();
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("messages_fts"), text("messages_fts_trigram")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let table = thing_2;
            if !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._lost_and_found:_table_columns",
                        Args::new([dest.clone(), table.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let mut done_3 = block(async {
                world
                    .call(
                        &dest,
                        "execute",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("INSERT INTO \"");
                            shown_4 += &shown(world, &table, ' ', "").await?;
                            shown_4.push_str("\" (\"");
                            shown_4 += &shown(world, &table, ' ', "").await?;
                            shown_4.push_str("\") VALUES ('rebuild')");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                put_item(world, &results, &table, text("rebuilt")).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &world.look_up("sqlite3:DatabaseError").await?,
                )
                .await?
                {
                    exc = Val::from(error_5.clone());
                    done_3 = block(async {
                        put_item(world, &results, &table, {
                            let mut shown_6 = String::new();
                            shown_6.push_str("rebuild failed: ");
                            shown_6 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_6)
                        })
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_3?;
        }
        Ok(results.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.admin._lost_and_found:_parse_sqlite3_cli_version",
        parse_sqlite3_cli_version
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:find_sqlite3_cli_refusal",
        find_sqlite3_cli_refusal
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:find_sqlite3_cli",
        find_sqlite3_cli
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_cli_supports_recover",
        cli_supports_recover
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:run_cli_lost_and_found_recover",
        run_cli_lost_and_found_recover
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_cli_recover_attempts",
        cli_recover_attempts
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_lost_and_found_db_usable",
        lost_and_found_db_usable
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_notnull_defaults",
        notnull_defaults
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_parse_sql_default",
        parse_sql_default
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_is_session_id",
        is_session_id
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_looks_like_source",
        looks_like_source
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_session_source_index",
        session_source_index
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:classify_lost_and_found_row",
        classify_lost_and_found_row
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_heuristic_started_at",
        heuristic_started_at
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_insert_prefix_row",
        insert_prefix_row
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_sessions_prefix_columns",
        sessions_prefix_columns
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_declared_types",
        declared_types
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_type_conflicts",
        type_conflicts
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_is_epoch",
        is_epoch
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_is_nonempty_str",
        is_nonempty_str
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:<lambda>:441",
        lambda
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_sentinel_holds",
        sentinel_holds
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_is_token",
        is_token
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_is_json_start",
        is_json_start
    ),
    code!("persistence.sqlite.admin._lost_and_found:_is_path", is_path),
    code!("persistence.sqlite.admin._lost_and_found:_is_url", is_url),
    code!(
        "persistence.sqlite.admin._lost_and_found:_blank_or",
        blank_or
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_blank_or.<locals>.<lambda>",
        blank_or_lambda
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:<lambda>:474",
        lambda_2
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:<lambda>:477",
        lambda_3
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:<lambda>:478",
        lambda_4
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:<lambda>:479",
        lambda_5
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:<lambda>:481",
        lambda_6
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_text_shape_holds",
        text_shape_holds
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_cell_fits",
        cell_fits
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_row_invariants_hold",
        row_invariants_hold
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:LayoutEvidence.__init__",
        layout_evidence_init
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:LayoutEvidence.add",
        layout_evidence_add
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:infer_physical_layouts",
        infer_physical_layouts
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:infer_physical_layouts.<locals>.fits",
        infer_physical_layouts_fits
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:infer_physical_layouts.<locals>.invariants_hold",
        infer_physical_layouts_invariants_hold
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:infer_physical_layouts.<locals>.accept",
        infer_physical_layouts_accept
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_insert_named_row",
        insert_named_row
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_execute_insert",
        execute_insert
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:_copy_direct_tables",
        copy_direct_tables
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:map_lost_and_found_rows",
        map_lost_and_found_rows
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:map_lost_and_found_rows.<locals>.records",
        map_lost_and_found_rows_records
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:stub_missing_parent_sessions",
        stub_missing_parent_sessions
    ),
    code!(
        "persistence.sqlite.admin._lost_and_found:rebuild_fts_indexes",
        rebuild_fts_indexes
    ),
];
