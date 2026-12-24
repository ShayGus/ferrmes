//! `hermes_cli.kanban_transfer` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_transfer:_placeholders`
fn placeholders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        world
            .call(
                &text(", "),
                "join",
                Args::new([op(
                    world,
                    Op::Mul,
                    &text("?"),
                    &call(world, "builtins:len", Args::new([items.clone()])).await?,
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.kanban_transfer:_snapshot_db`
fn snapshot_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let target = locals.take("target");
        let scope_1 = call(
            world,
            "contextlib:closing",
            Args::new([call(
                world,
                "sqlite3:connect",
                Args::new([call(world, "builtins:str", Args::new([source.clone()])).await?]),
            )
            .await?]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let src = entered_3;
            let scope_4 = call(
                world,
                "contextlib:closing",
                Args::new([call(
                    world,
                    "sqlite3:connect",
                    Args::new([call(world, "builtins:str", Args::new([target.clone()])).await?]),
                )
                .await?]),
            )
            .await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let dst = entered_6;
                world.call(&src, "backup", Args::new([dst.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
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

/// `hermes_cli.kanban_transfer:_scrub_local_state`
fn scrub_local_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world
            .call(
                &conn,
                "execute",
                Args::new([text("DELETE FROM kanban_notify_subs")]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("\n        UPDATE tasks\n           SET claim_lock           = NULL,\n               claim_expires        = NULL,\n               worker_pid           = NULL,\n               current_run_id       = NULL,\n               last_heartbeat_at    = NULL,\n               session_id           = NULL,\n               project_id           = NULL,\n               consecutive_failures = 0,\n               last_failure_error   = NULL\n        ")])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "UPDATE tasks SET status = 'ready' WHERE status = 'running'",
                )]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("\n        UPDATE task_runs\n           SET status            = 'released',\n               outcome           = COALESCE(outcome, 'reclaimed'),\n               ended_at          = COALESCE(ended_at, ?),\n               last_heartbeat_at = NULL\n         WHERE status = 'running'\n        "), Val::tuple([call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await?])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "UPDATE task_runs SET claim_lock = NULL, worker_pid = NULL",
                )]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_transfer:_write_json`
fn write_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let payload = locals.take("payload");
        world
            .call(
                &path,
                "write_text",
                Args::new([op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "json:dumps",
                        Args::new([payload.clone()])
                            .with("indent", Val::Int(2))
                            .with("ensure_ascii", Val::Bool(false)),
                    )
                    .await?,
                    &text("\n"),
                )
                .await?])
                .with("encoding", text("utf-8")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_transfer:_count_rows`
fn count_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.kanban_transfer:_COUNTED_TABLES")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let t = thing_3;
                new_1.put(
                    t.clone(),
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(
                                            &conn,
                                            "execute",
                                            Args::new([{
                                                let mut shown_4 = String::new();
                                                shown_4.push_str("SELECT COUNT(*) FROM ");
                                                shown_4 += &shown(world, &t, ' ', "").await?;
                                                Val::from(shown_4)
                                            }]),
                                        )
                                        .await?,
                                    "fetchone",
                                    Args::default(),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.kanban_transfer:export_board`
fn export_board(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let board = locals.take("board");
        let output_path = locals.take("output_path");
        let include_attachments = locals.take("include_attachments");
        let include_logs = locals.take("include_logs");
        let slug = {
            let first_1 = world
                .call(
                    &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                    "_normalize_board_slug",
                    Args::new([board.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                        "get_current_board",
                        Args::default(),
                    )
                    .await?
            }
        };
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                        "board_exists",
                        Args::new([slug.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("board ");
                        shown_2 += &shown(world, &slug, 'r', "").await?;
                        shown_2.push_str(" does not exist");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let db_path = world
            .call(
                &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                "kanban_db_path",
                Args::new([slug.clone()]),
            )
            .await?;
        if !(world
            .is_true(&world.call(&db_path, "exists", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:FileNotFoundError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("board ");
                        shown_3 += &shown(world, &slug, 'r', "").await?;
                        shown_3.push_str(" has no database at ");
                        shown_3 += &shown(world, &db_path, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let base = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.kanban_transfer:Path",
                                        Args::new([output_path.clone()]),
                                    )
                                    .await?,
                                    "expanduser",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                        "removesuffix",
                        Args::new([text(".tar.gz")]),
                    )
                    .await?,
                "removesuffix",
                Args::new([text(".tgz")]),
            )
            .await?;
        world
            .call(
                &world
                    .get(
                        &call(
                            world,
                            "hermes_cli.kanban_transfer:Path",
                            Args::new([base.clone()]),
                        )
                        .await?,
                        "parent",
                    )
                    .await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        let mut manifest = Val::None;
        let mut archive = Val::None;
        let scope_4 = call(world, "tempfile:TemporaryDirectory", Args::default()).await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
            let tmpdir = entered_6;
            let staged = op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.kanban_transfer:Path",
                    Args::new([tmpdir.clone()]),
                )
                .await?,
                &slug,
            )
            .await?;
            world
                .call(
                    &staged,
                    "mkdir",
                    Args::default().with("parents", Val::Bool(true)),
                )
                .await?;
            call(
                world,
                "hermes_cli.kanban_transfer:_snapshot_db",
                Args::new([
                    db_path.clone(),
                    op(world, Op::Div, &staged, &text("kanban.db")).await?,
                ]),
            )
            .await?;
            let mut counts = Val::None;
            let scope_7 = call(
                world,
                "contextlib:closing",
                Args::new([call(
                    world,
                    "sqlite3:connect",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([op(world, Op::Div, &staged, &text("kanban.db")).await?]),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
            let entered_9 = enter(world, &scope_7).await?;
            let done_8 = block(async {
                let snapshot = entered_9;
                call(
                    world,
                    "hermes_cli.kanban_transfer:_scrub_local_state",
                    Args::new([snapshot.clone()]),
                )
                .await?;
                world.call(&snapshot, "commit", Args::default()).await?;
                counts = call(
                    world,
                    "hermes_cli.kanban_transfer:_count_rows",
                    Args::new([snapshot.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let meta = world
                .call(
                    &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                    "read_board_metadata",
                    Args::new([slug.clone()]),
                )
                .await?;
            world
                .call(&meta, "pop", Args::new([text("db_path"), Val::None]))
                .await?;
            put_item(world, &meta, &text("default_workdir"), Val::None).await?;
            put_item(world, &meta, &text("project_id"), Val::None).await?;
            call(
                world,
                "hermes_cli.kanban_transfer:_write_json",
                Args::new([
                    op(world, Op::Div, &staged, &text("board.json")).await?,
                    meta.clone(),
                ]),
            )
            .await?;
            let attachments = if world.is_true(&include_attachments).await? {
                call(
                    world,
                    "hermes_cli.kanban_transfer:copy_regular_files",
                    Args::new([
                        world
                            .call(
                                &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                                "attachments_root",
                                Args::new([slug.clone()]),
                            )
                            .await?,
                        op(world, Op::Div, &staged, &text("attachments")).await?,
                    ]),
                )
                .await?
            } else {
                Val::Int(0)
            };
            let logs = if world.is_true(&include_logs).await? {
                call(
                    world,
                    "hermes_cli.kanban_transfer:copy_regular_files",
                    Args::new([
                        world
                            .call(
                                &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                                "worker_logs_dir",
                                Args::new([slug.clone()]),
                            )
                            .await?,
                        op(world, Op::Div, &staged, &text("logs")).await?,
                    ]),
                )
                .await?
            } else {
                Val::Int(0)
            };
            let get_version_info = world
                .look_up("hermes_cli.version_info:get_version_info")
                .await?;
            manifest = {
                let new_10 = NewDict::default();
                new_10.put(
                    text("format"),
                    world
                        .look_up("hermes_cli.kanban_transfer:ARCHIVE_FORMAT")
                        .await?,
                );
                new_10.put(
                    text("format_version"),
                    world
                        .look_up("hermes_cli.kanban_transfer:ARCHIVE_FORMAT_VERSION")
                        .await?,
                );
                new_10.put(text("board"), slug.clone());
                new_10.put(text("board_name"), {
                    let first_11 = world.call(&meta, "get", Args::new([text("name")])).await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        slug.clone()
                    }
                });
                new_10.put(
                    text("exported_at"),
                    call(
                        world,
                        "builtins:int",
                        Args::new([call(world, "time:time", Args::default()).await?]),
                    )
                    .await?,
                );
                new_10.put(
                    text("hermes_version"),
                    world
                        .get(
                            &world
                                .call(&get_version_info, "__call__", Args::default())
                                .await?,
                            "base_version",
                        )
                        .await?,
                );
                new_10.put(text("includes"), {
                    let new_12 = NewDict::default();
                    new_12.put(
                        text("attachments"),
                        call(
                            world,
                            "builtins:bool",
                            Args::new([include_attachments.clone()]),
                        )
                        .await?,
                    );
                    new_12.put(
                        text("logs"),
                        call(world, "builtins:bool", Args::new([include_logs.clone()])).await?,
                    );
                    new_12.done()
                });
                new_10.put(text("counts"), {
                    let new_13 = NewDict::default();
                    new_13.all(&counts, world).await?;
                    new_13.put(text("attachment_files"), attachments.clone());
                    new_13.put(text("log_files"), logs.clone());
                    new_13.done()
                });
                new_10.done()
            };
            call(
                world,
                "hermes_cli.kanban_transfer:_write_json",
                Args::new([
                    op(world, Op::Div, &staged, &text("manifest.json")).await?,
                    manifest.clone(),
                ]),
            )
            .await?;
            archive = call(
                world,
                "hermes_cli.kanban_transfer:make_targz",
                Args::new([base.clone(), tmpdir.clone(), slug.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_14 = NewDict::default();
            new_14.put(text("board"), slug.clone());
            new_14.put(text("archive"), archive.clone());
            new_14.put(
                text("size"),
                world
                    .get(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.kanban_transfer:Path",
                                    Args::new([archive.clone()]),
                                )
                                .await?,
                                "stat",
                                Args::default(),
                            )
                            .await?,
                        "st_size",
                    )
                    .await?,
            );
            new_14.put(
                text("counts"),
                item(world, &manifest, &text("counts")).await?,
            );
            new_14.done()
        })
    })
}

/// `hermes_cli.kanban_transfer:_available_slug`
fn available_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let preferred = locals.take("preferred");
        if (!equal(
            world,
            &preferred,
            &world
                .get(
                    &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                    "DEFAULT_BOARD",
                )
                .await?,
        )
        .await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                                    "board_dir",
                                    Args::new([preferred.clone()]),
                                )
                                .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(preferred.clone());
        }
        let stem = {
            let first_1 = world
                .call(
                    &item(
                        world,
                        &preferred,
                        &slice(world, Val::None, Val::Int(58), Val::None).await?,
                    )
                    .await?,
                    "rstrip",
                    Args::new([text("-_")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("board")
            }
        };
        let mut n = Val::Int(2);
        while world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                                "board_dir",
                                Args::new([{
                                    let mut shown_2 = String::new();
                                    shown_2 += &shown(world, &stem, ' ', "").await?;
                                    shown_2.push_str("-");
                                    shown_2 += &shown(world, &n, ' ', "").await?;
                                    Val::from(shown_2)
                                }]),
                            )
                            .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            n = change(world, Op::Add, &n, &Val::Int(1)).await?;
        }
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &stem, ' ', "").await?;
            shown_3.push_str("-");
            shown_3 += &shown(world, &n, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.kanban_transfer:_read_manifest`
fn read_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let path = op(world, Op::Div, &root, &text("manifest.json")).await?;
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "archive is not a Hermes kanban board export (no manifest.json)",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let mut manifest = Val::None;
        let mut done_1 = block(async {
            manifest = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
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
                &world.look_up("json:JSONDecodeError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("archive manifest is not valid JSON: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&manifest, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world
                    .call(&manifest, "get", Args::new([text("format")]))
                    .await?,
                &world
                    .look_up("hermes_cli.kanban_transfer:ARCHIVE_FORMAT")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("archive is not a Hermes kanban board export (format=");
                        shown_4 += &shown(
                            world,
                            &if world
                                .is_instance(&manifest, &world.name("builtins:dict")?)
                                .await?
                            {
                                world
                                    .call(&manifest, "get", Args::new([text("format")]))
                                    .await?
                            } else {
                                Val::None
                            },
                            'r',
                            "",
                        )
                        .await?;
                        shown_4.push_str(")");
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let version = world
            .call(&manifest, "get", Args::new([text("format_version")]))
            .await?;
        if !(world
            .is_instance(&version, &world.name("builtins:int")?)
            .await?)
            || (ordered(
                world,
                &version,
                &world
                    .look_up("hermes_cli.kanban_transfer:ARCHIVE_FORMAT_VERSION")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("archive format version ");
                        shown_5 += &shown(world, &version, 'r', "").await?;
                        shown_5.push_str(" is newer than this Hermes understands (max ");
                        shown_5 += &shown(
                            world,
                            &world
                                .look_up("hermes_cli.kanban_transfer:ARCHIVE_FORMAT_VERSION")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str(") — update Hermes and retry");
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(manifest.clone())
    })
}

/// `hermes_cli.kanban_transfer:_read_board_metadata`
fn read_board_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut raw = Val::None;
        let mut done_1 = block(async {
            raw = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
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
                    world.look_up("json:JSONDecodeError").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
            {
                raw.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.kanban_transfer:_copy_archive_rows`
fn copy_archive_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.kanban_transfer:_COUNTED_TABLES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let table = thing_2;
            let shipped = set(world, {
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("PRAGMA archive.table_info(");
                                shown_6 += &shown(world, &table, ' ', "").await?;
                                shown_6.push_str(")");
                                Val::from(shown_6)
                            }]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let r = thing_5;
                    all_3.push(item(world, &r, &text("name")).await?);
                }
                all_3
            })
            .await?;
            let cols = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([{
                                        let mut shown_10 = String::new();
                                        shown_10.push_str("PRAGMA main.table_info(");
                                        shown_10 += &shown(world, &table, ' ', "").await?;
                                        shown_10.push_str(")");
                                        Val::from(shown_10)
                                    }]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let r = thing_9;
                            if !(contains(world, &shipped, &item(world, &r, &text("name")).await?)
                                .await?)
                            {
                                continue;
                            }
                            all_7.push(item(world, &r, &text("name")).await?);
                        }
                        all_7
                    })]),
                )
                .await?;
            if world.is_true(&cols).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_11 = String::new();
                            shown_11.push_str("INSERT INTO main.");
                            shown_11 += &shown(world, &table, ' ', "").await?;
                            shown_11.push_str(" (");
                            shown_11 += &shown(world, &cols, ' ', "").await?;
                            shown_11.push_str(") SELECT ");
                            shown_11 += &shown(world, &cols, ' ', "").await?;
                            shown_11.push_str(" FROM archive.");
                            shown_11 += &shown(world, &table, ' ', "").await?;
                            Val::from(shown_11)
                        }]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_transfer:_relocate_imported_rows`
fn relocate_imported_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let slug = locals.take("slug");
        let warnings = list(vec![]);
        let now = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let attachments_dir = world
            .call(
                &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                "attachments_root",
                Args::new([slug.clone()]),
            )
            .await?;
        let mut rehomed = Val::None;
        let mut parked = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
call(world, "hermes_cli.kanban_transfer:_copy_archive_rows", Args::new([conn.clone()])).await?;
call(world, "hermes_cli.kanban_transfer:_scrub_local_state", Args::new([conn.clone()])).await?;
let value_3 = Val::Int(0);
let mut dropped = value_3.clone();
rehomed = value_3.clone();
let mut row = Val::None;
let mut each_4 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, task_id, stored_path FROM task_attachments")])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
row = thing_5;
let landed = op(world, Op::Div, &op(world, Op::Div, &attachments_dir, &item(world, &row, &text("task_id")).await?).await?, &world.get(&call(world, "hermes_cli.kanban_transfer:Path", Args::new([item(world, &row, &text("stored_path")).await?])).await?, "name").await?).await?;
if world.is_true(&world.call(&landed, "is_file", Args::default()).await?).await? {
world.call(&conn, "execute", Args::new([text("UPDATE task_attachments SET stored_path = ? WHERE id = ?"), Val::tuple([call(world, "builtins:str", Args::new([landed.clone()])).await?, item(world, &row, &text("id")).await?])])).await?;
rehomed = change(world, Op::Add, &rehomed, &Val::Int(1)).await?;
}
else {
world.call(&conn, "execute", Args::new([text("DELETE FROM task_attachments WHERE id = ?"), Val::tuple([item(world, &row, &text("id")).await?])])).await?;
dropped = change(world, Op::Add, &dropped, &Val::Int(1)).await?;
}
}
if world.is_true(&dropped).await? {
world.call(&warnings, "append", Args::new([{ let mut shown_6 = String::new();
shown_6 += &shown(world, &dropped, ' ', "").await?;
shown_6.push_str(" attachment record(s) dropped — the files were not in the archive");
Val::from(shown_6) }])).await?;
}
parked = list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT id FROM tasks WHERE workspace_kind IN ('dir', 'worktree') AND status IN (");
shown_10 += &shown(world, &call(world, "hermes_cli.kanban_transfer:_placeholders", Args::new([world.look_up("hermes_cli.kanban_transfer:_DISPATCHABLE_STATUSES").await?])).await?, ' ', "").await?;
shown_10.push_str(")");
Val::from(shown_10) }, world.look_up("hermes_cli.kanban_transfer:_DISPATCHABLE_STATUSES").await?])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let r = thing_9;
all_7.push(item(world, &r, &text("id")).await?);
}
all_7 });
world.call(&conn, "execute", Args::new([text("UPDATE tasks SET workspace_path = NULL, branch_name = NULL")])).await?;
if world.is_true(&parked).await? {
world.call(&conn, "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("UPDATE tasks SET status = 'triage' WHERE id IN (");
shown_11 += &shown(world, &call(world, "hermes_cli.kanban_transfer:_placeholders", Args::new([parked.clone()])).await?, ' ', "").await?;
shown_11.push_str(")");
Val::from(shown_11) }, parked.clone()])).await?;
world.call(&warnings, "append", Args::new([{ let mut shown_12 = String::new();
shown_12 += &shown(world, &call(world, "builtins:len", Args::new([parked.clone()])).await?, ' ', "").await?;
shown_12.push_str(" task(s) moved to triage — their workspace was a directory or git worktree on the exporting machine and needs to be pointed somewhere on this one");
Val::from(shown_12) }])).await?;
}
let mut each_13 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM tasks")])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
row = thing_14;
world.call(&conn, "execute", Args::new([text("INSERT INTO task_events (task_id, run_id, kind, payload, created_at) VALUES (?, NULL, 'imported', ?, ?)"), Val::tuple([item(world, &row, &text("id")).await?, call(world, "json:dumps", Args::new([{ let new_15 = NewDict::default();
new_15.put(text("board"), slug.clone());
new_15.put(text("parked"), Val::Bool(contains(world, &parked, &item(world, &row, &text("id")).await?).await?));
new_15.done() }]).with("ensure_ascii", Val::Bool(false))).await?, now.clone()])])).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            {
                let new_16 = NewDict::default();
                new_16.put(text("attachments"), rehomed.clone());
                new_16.put(
                    text("parked"),
                    call(world, "builtins:len", Args::new([parked.clone()])).await?,
                );
                new_16.done()
            },
            warnings.clone(),
        ]))
    })
}

/// `hermes_cli.kanban_transfer:import_board`
fn import_board(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let archive_path = locals.take("archive_path");
        let slug = locals.take("slug");
        let activate = locals.take("activate");
        let archive = world
            .call(
                &call(
                    world,
                    "hermes_cli.kanban_transfer:Path",
                    Args::new([archive_path.clone()]),
                )
                .await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(&world.call(&archive, "exists", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:FileNotFoundError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("archive not found: ");
                        shown_1 += &shown(world, &archive, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let roots = call(
            world,
            "hermes_cli.kanban_transfer:archive_root_dirs",
            Args::new([archive.clone()]),
        )
        .await?;
        if !equal(
            world,
            &call(world, "builtins:len", Args::new([roots.clone()])).await?,
            &Val::Int(1),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "a kanban board archive must contain exactly one top-level directory",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let archive_root = world.call(&roots, "pop", Args::default()).await?;
        let mut manifest = Val::None;
        let mut requested = Val::None;
        let mut target = Val::None;
        let mut name = Val::None;
        let mut stats = Val::None;
        let mut warnings = Val::None;
        let mut counts = Val::None;
        let scope_2 = call(world, "tempfile:TemporaryDirectory", Args::default()).await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
let tmpdir = entered_4;
let staging = call(world, "hermes_cli.kanban_transfer:Path", Args::new([tmpdir.clone()])).await?;
call(world, "hermes_cli.kanban_transfer:safe_extract_targz", Args::new([archive.clone(), staging.clone()])).await?;
let extracted = op(world, Op::Div, &staging, &archive_root).await?;
manifest = call(world, "hermes_cli.kanban_transfer:_read_manifest", Args::new([extracted.clone()])).await?;
let staged_db = op(world, Op::Div, &extracted, &text("kanban.db")).await?;
if !(world.is_true(&world.call(&staged_db, "is_file", Args::default()).await?).await?) {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("archive is missing kanban.db")])).await?).await);
}
requested = world.call(&world.look_up("hermes_cli.kanban_transfer:kb").await?, "_normalize_board_slug", Args::new([{ let first_6 = slug.clone();
if world.is_true(&first_6).await? { first_6 } else { { let first_5 = world.call(&manifest, "get", Args::new([text("board")])).await?;
if world.is_true(&first_5).await? { first_5 } else { archive_root.clone() } } } }])).await?;
if !world.is_true(&requested).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("cannot determine a board name from the archive — pass one explicitly with --as <slug>")])).await?).await);
}
target = call(world, "hermes_cli.kanban_transfer:_available_slug", Args::new([requested.clone()])).await?;
let staged_meta = call(world, "hermes_cli.kanban_transfer:_read_board_metadata", Args::new([op(world, Op::Div, &extracted, &text("board.json")).await?])).await?;
world.call(&world.look_up("hermes_cli.kanban_transfer:kb").await?, "init_db", Args::default().with("db_path", staged_db.clone())).await?;
let board_root = world.call(&world.look_up("hermes_cli.kanban_transfer:kb").await?, "board_dir", Args::new([target.clone()])).await?;
if !equal(world, &world.call(&world.look_up("hermes_cli.kanban_transfer:kb").await?, "kanban_db_path", Args::default().with("board", target.clone())).await?, &op(world, Op::Div, &board_root, &text("kanban.db")).await?).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("cannot import a new board while the database is pinned elsewhere")])).await?).await);
}
world.call(&board_root, "mkdir", Args::default().with("parents", Val::Bool(true)).with("exist_ok", Val::Bool(true))).await?;
let mut each_7 = Each::of(world, &Val::tuple([text("attachments"), text("logs")])).await?;
while let Some(thing_8) = each_7.next(world).await? {
let tree = thing_8;
let src = op(world, Op::Div, &extracted, &tree).await?;
if world.is_true(&world.call(&src, "is_dir", Args::default()).await?).await? {
call(world, "shutil:move", Args::new([call(world, "builtins:str", Args::new([src.clone()])).await?, call(world, "builtins:str", Args::new([op(world, Op::Div, &board_root, &tree).await?])).await?])).await?;
}
}
name = call(world, "builtins:str", Args::new([{ let first_10 = world.call(&staged_meta, "get", Args::new([text("name")])).await?;
if world.is_true(&first_10).await? { first_10 } else { { let first_9 = world.call(&manifest, "get", Args::new([text("board_name")])).await?;
if world.is_true(&first_9).await? { first_9 } else { target.clone() } } } }])).await?;
world.call(&world.look_up("hermes_cli.kanban_transfer:kb").await?, "write_board_metadata", Args::new([target.clone()]).with("name", name.clone()).with("description", call(world, "builtins:str", Args::new([{ let first_11 = world.call(&staged_meta, "get", Args::new([text("description")])).await?;
if world.is_true(&first_11).await? { first_11 } else { text("") } }])).await?).with("icon", call(world, "builtins:str", Args::new([{ let first_12 = world.call(&staged_meta, "get", Args::new([text("icon")])).await?;
if world.is_true(&first_12).await? { first_12 } else { text("") } }])).await?).with("color", call(world, "builtins:str", Args::new([{ let first_13 = world.call(&staged_meta, "get", Args::new([text("color")])).await?;
if world.is_true(&first_13).await? { first_13 } else { text("") } }])).await?).with("archived", Val::Bool(false))).await?;
world.call(&world.look_up("hermes_cli.kanban_transfer:kb").await?, "init_db", Args::default().with("board", target.clone())).await?;
let scope_14 = world.call(&world.look_up("hermes_cli.kanban_transfer:kbc").await?, "connect_closing", Args::default().with("board", target.clone())).await?;
let entered_16 = enter(world, &scope_14).await?;
let done_15 = block(async {
let conn = entered_16;
world.call(&conn, "execute", Args::new([text("ATTACH DATABASE ? AS archive"), Val::tuple([call(world, "builtins:str", Args::new([staged_db.clone()])).await?])])).await?;
let done_17 = block(async {
let [part_18, part_19] = unpack(world, &call(world, "hermes_cli.kanban_transfer:_relocate_imported_rows", Args::new([conn.clone(), target.clone()])).await?).await?;
stats = part_18;
warnings = part_19;
Ok(Flow::Next)
}).await;
let end_20 = block(async {
world.call(&conn, "execute", Args::new([text("DETACH DATABASE archive")])).await?;
Ok(Flow::Next)
}).await?;
match end_20 {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
match done_17? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
counts = call(world, "hermes_cli.kanban_transfer:_count_rows", Args::new([conn.clone()])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_14, done_15).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&activate).await? {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                    "set_current_board",
                    Args::new([target.clone()]),
                )
                .await?;
        }
        Ok({
            let new_21 = NewDict::default();
            new_21.put(text("board"), target.clone());
            new_21.put(text("requested_board"), requested.clone());
            new_21.put(
                text("renamed"),
                Val::Bool(!equal(world, &target, &requested).await?),
            );
            new_21.put(text("name"), name.clone());
            new_21.put(
                text("path"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                            "board_dir",
                            Args::new([target.clone()]),
                        )
                        .await?]),
                )
                .await?,
            );
            new_21.put(
                text("db_path"),
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &world.look_up("hermes_cli.kanban_transfer:kb").await?,
                            "kanban_db_path",
                            Args::new([target.clone()]),
                        )
                        .await?]),
                )
                .await?,
            );
            new_21.put(text("source"), {
                let new_22 = NewDict::default();
                new_22.put(
                    text("board"),
                    world
                        .call(&manifest, "get", Args::new([text("board")]))
                        .await?,
                );
                new_22.put(
                    text("exported_at"),
                    world
                        .call(&manifest, "get", Args::new([text("exported_at")]))
                        .await?,
                );
                new_22.put(
                    text("hermes_version"),
                    world
                        .call(&manifest, "get", Args::new([text("hermes_version")]))
                        .await?,
                );
                new_22.done()
            });
            new_21.put(text("counts"), counts.clone());
            new_21.put(
                text("attachments_restored"),
                item(world, &stats, &text("attachments")).await?,
            );
            new_21.put(
                text("tasks_parked"),
                item(world, &stats, &text("parked")).await?,
            );
            new_21.put(text("warnings"), warnings.clone());
            new_21.put(
                text("activated"),
                call(world, "builtins:bool", Args::new([activate.clone()])).await?,
            );
            new_21.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_transfer:_placeholders", placeholders),
    code!("hermes_cli.kanban_transfer:_snapshot_db", snapshot_db),
    code!(
        "hermes_cli.kanban_transfer:_scrub_local_state",
        scrub_local_state
    ),
    code!("hermes_cli.kanban_transfer:_write_json", write_json),
    code!("hermes_cli.kanban_transfer:_count_rows", count_rows),
    code!("hermes_cli.kanban_transfer:export_board", export_board),
    code!("hermes_cli.kanban_transfer:_available_slug", available_slug),
    code!("hermes_cli.kanban_transfer:_read_manifest", read_manifest),
    code!(
        "hermes_cli.kanban_transfer:_read_board_metadata",
        read_board_metadata
    ),
    code!(
        "hermes_cli.kanban_transfer:_copy_archive_rows",
        copy_archive_rows
    ),
    code!(
        "hermes_cli.kanban_transfer:_relocate_imported_rows",
        relocate_imported_rows
    ),
    code!("hermes_cli.kanban_transfer:import_board", import_board),
];
