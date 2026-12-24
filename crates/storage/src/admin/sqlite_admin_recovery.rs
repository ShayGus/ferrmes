//! `persistence.sqlite.admin._recovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.admin._recovery:_sidecar_path`
fn sidecar_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let suffix = locals.take("suffix");
        Ok(if !world.is_true(&suffix).await? {
            db_path.clone()
        } else {
            world
                .call(
                    &db_path,
                    "with_name",
                    Args::new([
                        op(world, Op::Add, &world.get(&db_path, "name").await?, &suffix).await?,
                    ]),
                )
                .await?
        })
    })
}

/// `persistence.sqlite.admin._recovery:_resolved_output_path`
fn resolved_output_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        op(
            world,
            Op::Div,
            &world
                .call(
                    &world
                        .get(
                            &world.call(&path, "expanduser", Args::default()).await?,
                            "parent",
                        )
                        .await?,
                    "resolve",
                    Args::default().with("strict", Val::Bool(true)),
                )
                .await?,
            &world.get(&path, "name").await?,
        )
        .await
    })
}

/// `persistence.sqlite.admin._recovery:_validate_paths`
fn validate_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_path = locals.take("source_path");
        let output_path = locals.take("output_path");
        let work_dir = locals.take("work_dir");
        let source = world
            .call(
                &world
                    .call(&source_path, "expanduser", Args::default())
                    .await?,
                "resolve",
                Args::default().with("strict", Val::Bool(true)),
            )
            .await?;
        if !(world
            .is_true(&world.call(&source, "is_file", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._recovery:SessionRecoverySafetyError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Source is not a file: ");
                        shown_1 += &shown(world, &source, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut output = Val::None;
        if !output_path.is_none() {
            output = call(
                world,
                "persistence.sqlite.admin._recovery:_resolved_output_path",
                Args::new([output_path.clone()]),
            )
            .await?;
            let protected = set(world, {
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .look_up("persistence.sqlite.admin._recovery:_SIDECAR_SUFFIXES")
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let suffix_2 = thing_4;
                    all_2.push(
                        world
                            .call(
                                &call(
                                    world,
                                    "persistence.sqlite.admin._recovery:_sidecar_path",
                                    Args::new([source.clone(), suffix_2.clone()]),
                                )
                                .await?,
                                "resolve",
                                Args::default().with("strict", Val::Bool(false)),
                            )
                            .await?,
                    );
                }
                all_2
            })
            .await?;
            if contains(
                world,
                &protected,
                &world
                    .call(
                        &output,
                        "resolve",
                        Args::default().with("strict", Val::Bool(false)),
                    )
                    .await?,
            )
            .await?
            {
                return Err(raised(world, &call(world, "persistence.sqlite.admin._recovery:SessionRecoverySafetyError", Args::new([text("The recovery output must not be the source database or one of its journal sidecars.")])).await?).await);
            }
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up("persistence.sqlite.admin._recovery:_SIDECAR_SUFFIXES")
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let suffix = thing_6;
                let candidate = call(
                    world,
                    "persistence.sqlite.admin._recovery:_sidecar_path",
                    Args::new([output.clone(), suffix.clone()]),
                )
                .await?;
                if world
                    .is_true(
                        &call(world, "posixpath:lexists", Args::new([candidate.clone()])).await?,
                    )
                    .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._recovery:SessionRecoverySafetyError",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7
                                    .push_str("Refusing to overwrite existing recovery output: ");
                                shown_7 += &shown(world, &candidate, ' ', "").await?;
                                Val::from(shown_7)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
        }
        let work_root = if !work_dir.is_none() {
            world
                .call(
                    &world.call(&work_dir, "expanduser", Args::default()).await?,
                    "resolve",
                    Args::default().with("strict", Val::Bool(true)),
                )
                .await?
        } else {
            if !output.is_none() {
                world.get(&output, "parent").await?
            } else {
                world.get(&source, "parent").await?
            }
        };
        if !(world
            .is_true(&world.call(&work_root, "is_dir", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._recovery:SessionRecoverySafetyError",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8.push_str("Recovery work directory is not a directory: ");
                        shown_8 += &shown(world, &work_root, ' ', "").await?;
                        Val::from(shown_8)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            source.clone(),
            output.clone(),
            work_root.clone(),
        ]))
    })
}

/// `persistence.sqlite.admin._recovery:_source_fingerprint`
fn source_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let fingerprint = NewDict::default().done();
        let mut stat = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.admin._recovery:_SIDECAR_SUFFIXES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let suffix = thing_2;
            let path = call(
                world,
                "persistence.sqlite.admin._recovery:_sidecar_path",
                Args::new([source.clone(), suffix.clone()]),
            )
            .await?;
            if world
                .is_true(&world.call(&path, "exists", Args::default()).await?)
                .await?
            {
                stat = world.call(&path, "stat", Args::default()).await?;
                let new_4 = {
                    let new_3 = NewDict::default();
                    new_3.put(text("size"), world.get(&stat, "st_size").await?);
                    new_3.put(text("mtime_ns"), world.get(&stat, "st_mtime_ns").await?);
                    new_3.done()
                };
                put_item(
                    world,
                    &fingerprint,
                    &{
                        let first_5 = suffix.clone();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("main")
                        }
                    },
                    new_4,
                )
                .await?;
            }
        }
        Ok(fingerprint.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_format_bytes`
fn format_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let units = Val::tuple([
            text("B"),
            text("KiB"),
            text("MiB"),
            text("GiB"),
            text("TiB"),
        ]);
        let mut amount = call(world, "builtins:float", Args::new([value.clone()])).await?;
        let mut each_1 = Each::of(world, &units).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let unit = thing_2;
            if (ordered(world, &amount, &Val::Int(1024), std::cmp::Ordering::is_lt).await?)
                || (equal(world, &unit, &item(world, &units, &Val::Int(-1)).await?).await?)
            {
                return Ok({
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &amount, ' ', ".1f").await?;
                    shown_3.push_str(" ");
                    shown_3 += &shown(world, &unit, ' ', "").await?;
                    Val::from(shown_3)
                });
            }
            amount = change(world, Op::Div, &amount, &Val::Int(1024)).await?;
        }
        Ok({
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &value, ' ', "").await?;
            shown_4.push_str(" B");
            Val::from(shown_4)
        })
    })
}

/// `persistence.sqlite.admin._recovery:_same_filesystem`
fn same_filesystem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world
                        .get(
                            &call(world, "os:stat", Args::new([left.clone()])).await?,
                            "st_dev",
                        )
                        .await?,
                    &world
                        .get(
                            &call(world, "os:stat", Args::new([right.clone()])).await?,
                            "st_dev",
                        )
                        .await?,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(
                        equal(
                            world,
                            &world
                                .call(
                                    &world.get(&left, "anchor").await?,
                                    "casefold",
                                    Args::default(),
                                )
                                .await?,
                            &world
                                .call(
                                    &world.get(&right, "anchor").await?,
                                    "casefold",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?,
                    )));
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

/// `persistence.sqlite.admin._recovery:_disk_space_preflight`
fn disk_space_preflight(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let work_root = locals.take("work_root");
        let output_parent = locals.take("output_parent");
        let bundle_bytes = call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "persistence.sqlite.admin._recovery:_source_fingerprint",
                                Args::new([source.clone()]),
                            )
                            .await?,
                            "values",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let info = thing_3;
                    all_1.push(item(world, &info, &text("size")).await?);
                }
                all_1
            })]),
        )
        .await?;
        let output_allowance = if !output_parent.is_none() {
            bundle_bytes.clone()
        } else {
            Val::Int(0)
        };
        let headroom = call(
            world,
            "builtins:max",
            Args::new([
                world
                    .look_up("persistence.sqlite.admin._recovery:_MINIMUM_SPACE_HEADROOM")
                    .await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([op(
                        world,
                        Op::Mul,
                        &op(world, Op::Add, &bundle_bytes, &output_allowance).await?,
                        &Val::Float(0.05),
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let work_free = call(
            world,
            "builtins:int",
            Args::new([world
                .get(
                    &call(world, "shutil:disk_usage", Args::new([work_root.clone()])).await?,
                    "free",
                )
                .await?]),
        )
        .await?;
        let report = {
            let new_4 = NewDict::default();
            new_4.put(text("source_bundle_bytes"), bundle_bytes.clone());
            new_4.put(text("estimated_output_bytes"), output_allowance.clone());
            new_4.put(text("headroom_bytes"), headroom.clone());
            new_4.put(
                text("work_dir"),
                call(world, "builtins:str", Args::new([work_root.clone()])).await?,
            );
            new_4.put(text("work_dir_free_bytes"), work_free.clone());
            new_4.done()
        };
        if output_parent.is_none()
            || world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._recovery:_same_filesystem",
                        Args::new([work_root.clone(), output_parent.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            let required = op(
                world,
                Op::Add,
                &op(world, Op::Add, &bundle_bytes, &output_allowance).await?,
                &headroom,
            )
            .await?;
            world
                .call(
                    &report,
                    "update",
                    Args::default()
                        .with("shared_filesystem", Val::Bool(true))
                        .with("work_dir_required_bytes", required.clone()),
                )
                .await?;
            if ordered(world, &work_free, &required, std::cmp::Ordering::is_lt).await? {
                return Err(raised(world, &call(world, "persistence.sqlite.admin._recovery:SessionRecoverySafetyError", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("Not enough free disk space for a safe recovery copy: ");
shown_5 += &shown(world, &call(world, "persistence.sqlite.admin._recovery:_format_bytes", Args::new([work_free.clone()])).await?, ' ', "").await?;
shown_5.push_str(" available at ");
shown_5 += &shown(world, &work_root, ' ', "").await?;
shown_5.push_str(", ");
shown_5 += &shown(world, &call(world, "persistence.sqlite.admin._recovery:_format_bytes", Args::new([required.clone()])).await?, ' ', "").await?;
shown_5.push_str(" required (");
shown_5 += &shown(world, &call(world, "persistence.sqlite.admin._recovery:_format_bytes", Args::new([bundle_bytes.clone()])).await?, ' ', "").await?;
shown_5.push_str(" source bundle + ");
shown_5 += &shown(world, &call(world, "persistence.sqlite.admin._recovery:_format_bytes", Args::new([output_allowance.clone()])).await?, ' ', "").await?;
shown_5.push_str(" output allowance + ");
shown_5 += &shown(world, &call(world, "persistence.sqlite.admin._recovery:_format_bytes", Args::new([headroom.clone()])).await?, ' ', "").await?;
shown_5.push_str(" headroom). Use --work-dir or --output on a filesystem with more free space.");
Val::from(shown_5) }])).await?).await);
            }
            return Ok(report.clone());
        }
        let output_free = call(
            world,
            "builtins:int",
            Args::new([world
                .get(
                    &call(
                        world,
                        "shutil:disk_usage",
                        Args::new([output_parent.clone()]),
                    )
                    .await?,
                    "free",
                )
                .await?]),
        )
        .await?;
        let work_required = op(world, Op::Add, &bundle_bytes, &headroom).await?;
        let output_required = op(world, Op::Add, &output_allowance, &headroom).await?;
        world
            .call(
                &report,
                "update",
                Args::new([{
                    let new_6 = NewDict::default();
                    new_6.put(text("shared_filesystem"), Val::Bool(false));
                    new_6.put(text("work_dir_required_bytes"), work_required.clone());
                    new_6.put(
                        text("output_dir"),
                        call(world, "builtins:str", Args::new([output_parent.clone()])).await?,
                    );
                    new_6.put(text("output_dir_free_bytes"), output_free.clone());
                    new_6.put(text("output_dir_required_bytes"), output_required.clone());
                    new_6.done()
                }]),
            )
            .await?;
        let shortages = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([work_root.clone(), work_free.clone(), work_required.clone()]),
                    Val::tuple([
                        output_parent.clone(),
                        output_free.clone(),
                        output_required.clone(),
                    ]),
                ]),
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11, part_12] = unpack(world, &thing_9).await?;
                let where_ = part_10;
                let free = part_11;
                let required_2 = part_12;
                if !(ordered(world, &free, &required_2, std::cmp::Ordering::is_lt).await?) {
                    continue;
                }
                all_7.push({
                    let mut shown_13 = String::new();
                    shown_13 += &shown(world, &where_, ' ', "").await?;
                    shown_13.push_str(": ");
                    shown_13 += &shown(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._recovery:_format_bytes",
                            Args::new([free.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_13.push_str(" available, ");
                    shown_13 += &shown(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._recovery:_format_bytes",
                            Args::new([required_2.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_13.push_str(" required");
                    Val::from(shown_13)
                });
            }
            all_7
        });
        if world.is_true(&shortages).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._recovery:SessionRecoverySafetyError",
                    Args::new([{
                        let mut shown_14 = String::new();
                        shown_14.push_str("Not enough free disk space for safe recovery: ");
                        shown_14 += &shown(
                            world,
                            &world
                                .call(&text("; "), "join", Args::new([shortages.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_14.push_str(". Choose work/output filesystems with more free space.");
                        Val::from(shown_14)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(report.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_copy_source_bundle`
fn copy_source_bundle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let snapshot_dir = locals.take("snapshot_dir");
        let liveconnectionerror = world
            .look_up("hermes_cli.sqlite_safe_read:LiveConnectionError")
            .await?;
        let offline_file_access = world
            .look_up("hermes_cli.sqlite_safe_read:offline_file_access")
            .await?;
        let snapshot_source = op(
            world,
            Op::Div,
            &snapshot_dir,
            &world.get(&source, "name").await?,
        )
        .await?;
        let copied = list(vec![]);
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &offline_file_access,
                    "__call__",
                    Args::new([source.clone()]).with("what", text("snapshot")),
                )
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                let mut destination_part = Val::None;
                let mut each_4 = Each::of(
                    world,
                    &world
                        .look_up("persistence.sqlite.admin._recovery:_SIDECAR_SUFFIXES")
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let suffix = thing_5;
                    let source_part = call(
                        world,
                        "persistence.sqlite.admin._recovery:_sidecar_path",
                        Args::new([source.clone(), suffix.clone()]),
                    )
                    .await?;
                    if world
                        .is_true(&world.call(&source_part, "exists", Args::default()).await?)
                        .await?
                    {
                        destination_part = call(
                            world,
                            "persistence.sqlite.admin._recovery:_sidecar_path",
                            Args::new([snapshot_source.clone(), suffix.clone()]),
                        )
                        .await?;
                        call(
                            world,
                            "shutil:copy2",
                            Args::new([source_part.clone(), destination_part.clone()]),
                        )
                        .await?;
                        world
                            .call(
                                &copied,
                                "append",
                                Args::new([world.get(&destination_part, "name").await?]),
                            )
                            .await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &liveconnectionerror).await? {
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._recovery:SessionRecoverySafetyError",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::tuple([snapshot_source.clone(), copied.clone()]))
    })
}

/// `persistence.sqlite.admin._recovery:_table_columns`
fn table_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        Ok(list({
            let mut all_1 = Vec::new();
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
                all_1.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &Val::Int(1)).await?]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.admin._recovery:_count_rows`
fn count_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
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
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("SELECT COUNT(*) FROM \"");
                                    shown_1 += &shown(world, &table, ' ', "").await?;
                                    shown_1.push_str("\"");
                                    Val::from(shown_1)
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
        .await
    })
}

/// `persistence.sqlite.admin._recovery:_connect`
fn connect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "sqlite3:connect",
            Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?])
                .with("isolation_level", Val::None)
                .with("timeout", Val::Float(1.0)),
        )
        .await
    })
}

/// `persistence.sqlite.admin._recovery:_immediate_transaction`
fn immediate_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world
            .call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")]))
            .await?;
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            world
                .call(&conn, "execute", Args::new([text("COMMIT")]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world
                        .call(&conn, "execute", Args::new([text("ROLLBACK")]))
                        .await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_compatible_columns`
fn compatible_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let destination = locals.take("destination");
        let table = locals.take("table");
        let result = locals.take("result");
        let source_columns = call(
            world,
            "persistence.sqlite.admin._recovery:_table_columns",
            Args::new([source.clone(), table.clone()]),
        )
        .await?;
        let columns = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._recovery:_table_columns",
                    Args::new([destination.clone(), table.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let column = thing_3;
                if !(contains(world, &source_columns, &column).await?) {
                    continue;
                }
                all_1.push(column.clone());
            }
            all_1
        });
        put_item(world, &result, &text("columns"), columns.clone()).await?;
        if !world.is_true(&source_columns).await? {
            put_item(world, &result, &text("status"), text("missing")).await?;
            return Ok(Val::None);
        }
        if !world.is_true(&columns).await? {
            put_item(world, &result, &text("status"), text("failed")).await?;
            put_item(
                world,
                &result,
                &text("error"),
                text("source and destination have no compatible columns"),
            )
            .await?;
            return Ok(Val::None);
        }
        Ok(columns.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_quoted_columns`
fn quoted_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let columns = locals.take("columns");
        Ok(Val::tuple([
            world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &columns).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let column = thing_3;
                            all_1.push({
                                let mut shown_4 = String::new();
                                shown_4.push_str("\"");
                                shown_4 += &shown(world, &column, ' ', "").await?;
                                shown_4.push_str("\"");
                                Val::from(shown_4)
                            });
                        }
                        all_1
                    })]),
                )
                .await?,
            world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &columns).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let _unused = thing_7;
                            all_5.push(text("?"));
                        }
                        all_5
                    })]),
                )
                .await?,
        ]))
    })
}

/// `persistence.sqlite.admin._recovery:_copy_rows`
fn copy_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let destination = locals.take("destination");
        let select_sql = locals.take("select_sql");
        let params = locals.take("params");
        let insert_sql = locals.take("insert_sql");
        let table = locals.take("table");
        let chunk_size = locals.take("chunk_size");
        let progress_cb = locals.take("progress_cb");
        let expected_rows = locals.take("expected_rows");
        let result = locals.take("result");
        let mut done_1 = block(async {
            let cursor = world
                .call(
                    &source,
                    "execute",
                    Args::new([select_sql.clone(), params.clone()]),
                )
                .await?;
            loop {
                let rows = world
                    .call(&cursor, "fetchmany", Args::new([chunk_size.clone()]))
                    .await?;
                if !world.is_true(&rows).await? {
                    break;
                }
                let scope_2 = call(
                    world,
                    "persistence.sqlite.admin._recovery:_immediate_transaction",
                    Args::new([destination.clone()]),
                )
                .await?;
                enter(world, &scope_2).await?;
                let done_3 = block(async {
                    world
                        .call(
                            &destination,
                            "executemany",
                            Args::new([insert_sql.clone(), rows.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_2, done_3).await?;
                let own_4 = result.clone();
                let index_5 = text("copied_rows");
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_4, &index_5).await?,
                    &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                )
                .await?;
                put_item(world, &own_4, &index_5, new).await?;
                if !progress_cb.is_none() {
                    world
                        .call(
                            &progress_cb,
                            "__call__",
                            Args::new([{
                                let new_6 = NewDict::default();
                                new_6.put(text("table"), table.clone());
                                new_6.put(
                                    text("copied_rows"),
                                    item(world, &result, &text("copied_rows")).await?,
                                );
                                new_6.put(text("source_rows"), expected_rows.clone());
                                new_6.done()
                            }]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_7.clone());
                done_1 = block(async {
                    put_item(
                        world,
                        &result,
                        &text("status"),
                        if world
                            .is_true(&item(world, &result, &text("copied_rows")).await?)
                            .await?
                        {
                            text("partial")
                        } else {
                            text("failed")
                        },
                    )
                    .await?;
                    put_item(
                        world,
                        &result,
                        &text("error"),
                        call(world, "builtins:str", Args::new([exc.clone()])).await?,
                    )
                    .await?;
                    return Ok(Flow::Return(result.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if expected_rows.is_none()
            || (equal(
                world,
                &item(world, &result, &text("copied_rows")).await?,
                &expected_rows,
            )
            .await?)
        {
            put_item(world, &result, &text("status"), text("complete")).await?;
        } else {
            put_item(world, &result, &text("status"), text("partial")).await?;
            put_item(world, &result, &text("error"), {
                let mut shown_8 = String::new();
                shown_8.push_str("copied ");
                shown_8 += &shown(
                    world,
                    &item(world, &result, &text("copied_rows")).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_8.push_str(" of ");
                shown_8 += &shown(world, &expected_rows, ' ', "").await?;
                shown_8.push_str(" readable rows");
                Val::from(shown_8)
            })
            .await?;
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_table_inventory`
fn table_inventory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("available"), Val::Bool(false));
            new_1.put(text("columns"), list(vec![]));
            new_1.put(text("rows"), Val::None);
            new_1.done()
        };
        let mut done_2 = block(async {
            let columns = call(
                world,
                "persistence.sqlite.admin._recovery:_table_columns",
                Args::new([conn.clone(), table.clone()]),
            )
            .await?;
            if !world.is_true(&columns).await? {
                return Ok(Flow::Return(result.clone()));
            }
            world
                .call(
                    &result,
                    "update",
                    Args::default()
                        .with("available", Val::Bool(true))
                        .with("columns", columns.clone()),
                )
                .await?;
            put_item(
                world,
                &result,
                &text("rows"),
                call(
                    world,
                    "persistence.sqlite.admin._recovery:_count_rows",
                    Args::new([conn.clone(), table.clone()]),
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    put_item(
                        world,
                        &result,
                        &text("error"),
                        call(world, "builtins:str", Args::new([exc.clone()])).await?,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_journal_mode`
fn journal_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = world
            .call(
                &world
                    .call(&conn, "execute", Args::new([text("PRAGMA journal_mode")]))
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.admin._recovery:_inspect_connection`
fn inspect_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world
            .call(
                &conn,
                "execute",
                Args::new([text("PRAGMA writable_schema=ON")]),
            )
            .await?;
        let report = {
            let new_1 = NewDict::default();
            new_1.put(text("tables"), NewDict::default().done());
            new_1.put(text("errors"), list(vec![]));
            new_1.put(text("warnings"), list(vec![]));
            new_1.done()
        };
        let mut done_2 = block(async {
            put_item(
                world,
                &report,
                &text("journal_mode"),
                call(
                    world,
                    "persistence.sqlite.admin._recovery:_journal_mode",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    put_item(world, &report, &text("journal_mode"), Val::None).await?;
                    world
                        .call(
                            &item(world, &report, &text("warnings")).await?,
                            "append",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("journal mode: ");
                                shown_4 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_2?;
        put_item(world, &report, &text("tables"), {
            let new_5 = NewDict::default();
            let mut each_6 = Each::of(
                world,
                &world
                    .look_up("persistence.sqlite.admin._recovery:_INVENTORY_TABLES")
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let table = thing_7;
                new_5.put(
                    table.clone(),
                    call(
                        world,
                        "persistence.sqlite.admin._recovery:_table_inventory",
                        Args::new([conn.clone(), table.clone()]),
                    )
                    .await?,
                );
            }
            new_5.done()
        })
        .await?;
        let mut each_8 = Each::of(world, &Val::tuple([text("sessions"), text("messages")])).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let required = thing_9;
            let table_report = item(
                world,
                &item(world, &report, &text("tables")).await?,
                &required,
            )
            .await?;
            if !(world
                .is_true(
                    &world
                        .call(&table_report, "get", Args::new([text("available")]))
                        .await?,
                )
                .await?)
                || (world
                    .call(&table_report, "get", Args::new([text("rows")]))
                    .await?
                    .is_none())
            {
                world
                    .call(
                        &item(world, &report, &text("errors")).await?,
                        "append",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("required table ");
                            shown_10 += &shown(world, &required, ' ', "").await?;
                            shown_10.push_str(" is not completely readable");
                            Val::from(shown_10)
                        }]),
                    )
                    .await?;
            }
        }
        put_item(
            world,
            &report,
            &text("recoverable"),
            Val::Bool(
                !(world
                    .is_true(&item(world, &report, &text("errors")).await?)
                    .await?),
            ),
        )
        .await?;
        Ok(report.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_snapshot_and_inspect`
fn snapshot_and_inspect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let work_root = locals.take("work_root");
        let before = call(
            world,
            "persistence.sqlite.admin._recovery:_source_fingerprint",
            Args::new([source.clone()]),
        )
        .await?;
        let temp_dir = call(
            world,
            "tempfile:TemporaryDirectory",
            Args::default()
                .with("prefix", text("hermes-session-recovery-"))
                .with(
                    "dir",
                    call(world, "builtins:str", Args::new([work_root.clone()])).await?,
                ),
        )
        .await?;
        let mut done_1 = block(async {
let [part_2, part_3] = unpack(world, &call(world, "persistence.sqlite.admin._recovery:_copy_source_bundle", Args::new([source.clone(), call(world, "persistence.sqlite.admin._recovery:Path", Args::new([world.get(&temp_dir, "name").await?])).await?])).await?).await?;
let snapshot_source = part_2;
let copied = part_3;
if !equal(world, &call(world, "persistence.sqlite.admin._recovery:_source_fingerprint", Args::new([source.clone()])).await?, &before).await? {
return Err(raised(world, &call(world, "persistence.sqlite.admin._recovery:SessionRecoverySafetyError", Args::new([text("The source database bundle changed while it was being copied. Stop every Hermes process using this profile and retry. This includes the interactive `hermes` CLI session this command may have been launched from: a running parent CLI writes session bookkeeping (compression ticks, context tracking) to state.db in the background and counts as a Hermes process even after the gateway is stopped. Run the recovery from a fresh shell with no `hermes` session open, or point --source at an immutable snapshot copy of the database.")])).await?).await);
}
let conn = call(world, "persistence.sqlite.admin._recovery:_connect", Args::new([snapshot_source.clone()])).await?;
let mut inspection = Val::None;
let done_4 = block(async {
inspection = call(world, "persistence.sqlite.admin._recovery:_inspect_connection", Args::new([conn.clone()])).await?;
Ok(Flow::Next)
}).await;
block(async {
world.call(&conn, "close", Args::default()).await?;
Ok(Flow::Next)
}).await?;
done_4?;
world.call(&inspection, "update", Args::default().with("source_bundle", copied.clone()).with("source_fingerprint", before.clone())).await?;
return Ok(Flow::Return(Val::tuple([temp_dir.clone(), snapshot_source.clone(), inspection.clone()])));
}).await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world.call(&temp_dir, "cleanup", Args::default()).await?;
                    return Err(error_6.clone());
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

/// `persistence.sqlite.admin._recovery:inspect_session_database`
fn inspect_session_database(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_path = locals.take("source_path");
        let work_dir = locals.take("work_dir");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.admin._recovery:_validate_paths",
                Args::new([source_path.clone()]).with("work_dir", work_dir.clone()),
            )
            .await?,
        )
        .await?;
        let source = part_1;
        let mut _unused = part_2;
        let work_root = part_3;
        let disk_space = call(
            world,
            "persistence.sqlite.admin._recovery:_disk_space_preflight",
            Args::new([source.clone(), work_root.clone(), Val::None]),
        )
        .await?;
        let [part_4, part_5, part_6] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.admin._recovery:_snapshot_and_inspect",
                Args::new([source.clone(), work_root.clone()]),
            )
            .await?,
        )
        .await?;
        let temp_dir = part_4;
        _unused = part_5;
        let inspection = part_6;
        let done_7 = block(async {
            return Ok(Flow::Return({
                let new_8 = NewDict::default();
                new_8.put(text("operation"), text("inspect"));
                new_8.put(
                    text("source"),
                    call(world, "builtins:str", Args::new([source.clone()])).await?,
                );
                new_8.put(text("disk_space"), disk_space.clone());
                new_8.all(&inspection, world).await?;
                new_8.put(
                    text("source_unchanged"),
                    Val::Bool(
                        equal(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.admin._recovery:_source_fingerprint",
                                Args::new([source.clone()]),
                            )
                            .await?,
                            &item(world, &inspection, &text("source_fingerprint")).await?,
                        )
                        .await?,
                    ),
                );
                new_8.done()
            }));
        })
        .await;
        block(async {
            world.call(&temp_dir, "cleanup", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_fresh_destination`
fn fresh_destination(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let output = locals.take("output");
        let topic_tables = locals.take("topic_tables");
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._recovery:StoreHolder",
            Args::new([output.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let destination_db = entered_3;
            if world.is_true(&topic_tables).await? {
                call(
                    world,
                    "persistence.sqlite.admin._recovery:apply_telegram_topic_migration",
                    Args::new([destination_db.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let conn = call(
            world,
            "persistence.sqlite.admin._recovery:_connect",
            Args::new([output.clone()]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text("PRAGMA foreign_keys=OFF")]),
            )
            .await?;
        Ok(conn.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_copy_table`
fn copy_table(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let destination = locals.take("destination");
        let table = locals.take("table");
        let salvage = locals.take("salvage");
        let chunk_size = locals.take("chunk_size");
        let progress_cb = locals.take("progress_cb");
        let source_rows = locals.take("source_rows");
        if equal(world, &table, &text("state_meta")).await? {
            return call(
                world,
                "persistence.sqlite.admin._recovery:_copy_state_meta",
                Args::new([source.clone(), destination.clone()])
                    .with("salvage", salvage.clone())
                    .with("chunk_size", chunk_size.clone())
                    .with("progress_cb", progress_cb.clone())
                    .with("source_rows", source_rows.clone()),
            )
            .await;
        }
        if world.is_true(&salvage).await? {
            return call(
                world,
                "persistence.sqlite.admin._recovery:_copy_table_salvage",
                Args::new([source.clone(), destination.clone(), table.clone()])
                    .with("chunk_size", chunk_size.clone())
                    .with("progress_cb", progress_cb.clone())
                    .with("source_rows", source_rows.clone()),
            )
            .await;
        }
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("source_rows"), source_rows.clone());
            new_1.put(text("copied_rows"), Val::Int(0));
            new_1.done()
        };
        let columns = call(
            world,
            "persistence.sqlite.admin._recovery:_compatible_columns",
            Args::new([
                source.clone(),
                destination.clone(),
                table.clone(),
                result.clone(),
            ]),
        )
        .await?;
        if columns.is_none() {
            return Ok(result.clone());
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.admin._recovery:_quoted_columns",
                Args::new([columns.clone()]),
            )
            .await?,
        )
        .await?;
        let quoted = part_2;
        let placeholders = part_3;
        call(
            world,
            "persistence.sqlite.admin._recovery:_copy_rows",
            Args::new([
                source.clone(),
                destination.clone(),
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("SELECT ");
                    shown_4 += &shown(world, &quoted, ' ', "").await?;
                    shown_4.push_str(" FROM \"");
                    shown_4 += &shown(world, &table, ' ', "").await?;
                    shown_4.push_str("\"");
                    Val::from(shown_4)
                },
                Val::tuple([]),
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str("INSERT INTO \"");
                    shown_5 += &shown(world, &table, ' ', "").await?;
                    shown_5.push_str("\" (");
                    shown_5 += &shown(world, &quoted, ' ', "").await?;
                    shown_5.push_str(") VALUES (");
                    shown_5 += &shown(world, &placeholders, ' ', "").await?;
                    shown_5.push_str(")");
                    Val::from(shown_5)
                },
            ])
            .with("table", table.clone())
            .with("chunk_size", chunk_size.clone())
            .with("progress_cb", progress_cb.clone())
            .with("expected_rows", source_rows.clone())
            .with("result", result.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.admin._recovery:_append_skipped_range`
fn append_skipped_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ranges = locals.take("ranges");
        let low = locals.take("low");
        let high = locals.take("high");
        let error = locals.take("error");
        if world.is_true(&ranges).await?
            && (equal(
                world,
                &op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &item(world, &ranges, &Val::Int(-1)).await?,
                        &text("high"),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
                &low,
            )
            .await?)
            && (equal(
                world,
                &item(
                    world,
                    &item(world, &ranges, &Val::Int(-1)).await?,
                    &text("error"),
                )
                .await?,
                &error,
            )
            .await?)
        {
            let new_1 = high.clone();
            put_item(
                world,
                &item(world, &ranges, &Val::Int(-1)).await?,
                &text("high"),
                new_1,
            )
            .await?;
            return Ok(Val::None);
        }
        world
            .call(
                &ranges,
                "append",
                Args::new([{
                    let new_2 = NewDict::default();
                    new_2.put(text("low"), low.clone());
                    new_2.put(text("high"), high.clone());
                    new_2.put(text("error"), error.clone());
                    new_2.done()
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_salvage_rowid_bounds`
fn salvage_rowid_bounds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let table = locals.take("table");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("errors"), list(vec![]));
            new_1.put(text("fallback_edges"), list(vec![]));
            new_1.done()
        };
        let rows = {
            let new_2 = NewDict::default();
            new_2.put(text("low"), Val::None);
            new_2.put(text("high"), Val::None);
            new_2.done()
        };
        let mut edge = Val::None;
        let mut row = Val::None;
        let mut exc = Val::None;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("low"), text("ASC")]),
                Val::tuple([text("high"), text("DESC")]),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            edge = part_5;
            let direction = part_6;
            let mut done_7 = block(async {
                row = world
                    .call(
                        &world
                            .call(
                                &source,
                                "execute",
                                Args::new([{
                                    let mut shown_8 = String::new();
                                    shown_8.push_str("SELECT rowid FROM \"");
                                    shown_8 += &shown(world, &table, ' ', "").await?;
                                    shown_8.push_str("\" ORDER BY rowid ");
                                    shown_8 += &shown(world, &direction, ' ', "").await?;
                                    shown_8.push_str(" LIMIT 1");
                                    Val::from(shown_8)
                                }]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                if !row.is_none() {
                    put_item(
                        world,
                        &rows,
                        &edge,
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &Val::Int(0)).await?]),
                        )
                        .await?,
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_7 {
                let error_9 = error_9.clone();
                if takes(
                    world,
                    &error_9,
                    &world.look_up("sqlite3:DatabaseError").await?,
                )
                .await?
                {
                    exc = Val::from(error_9.clone());
                    done_7 = block(async {
                        world
                            .call(
                                &item(world, &result, &text("errors")).await?,
                                "append",
                                Args::new([{
                                    let mut shown_10 = String::new();
                                    shown_10 += &shown(world, &edge, ' ', "").await?;
                                    shown_10.push_str(" rowid: ");
                                    shown_10 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_10)
                                }]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_7?;
        }
        if (item(world, &rows, &text("low")).await?.is_none())
            && (item(world, &rows, &text("high")).await?.is_none())
        {
            let new_11 = Val::Bool(true);
            put_item(
                world,
                &result,
                &if !(world
                    .is_true(&item(world, &result, &text("errors")).await?)
                    .await?)
                {
                    text("empty")
                } else {
                    text("unavailable")
                },
                new_11,
            )
            .await?;
            return Ok(result.clone());
        }
        let missing = list({
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(world, &Val::tuple([text("low"), text("high")])).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let edge_2 = thing_14;
                if !(item(world, &rows, &edge_2).await?.is_none()) {
                    continue;
                }
                all_12.push(edge_2.clone());
            }
            all_12
        });
        if world.is_true(&missing).await? {
            let mut aggregate = Val::None;
            let mut done_15 = block(async {
                aggregate = world
                    .call(
                        &world
                            .call(
                                &source,
                                "execute",
                                Args::new([{
                                    let mut shown_16 = String::new();
                                    shown_16.push_str("SELECT min(rowid), max(rowid) FROM \"");
                                    shown_16 += &shown(world, &table, ' ', "").await?;
                                    shown_16.push_str("\"");
                                    Val::from(shown_16)
                                }]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_17) = &done_15 {
                let error_17 = error_17.clone();
                if takes(
                    world,
                    &error_17,
                    &world.look_up("sqlite3:DatabaseError").await?,
                )
                .await?
                {
                    exc = Val::from(error_17.clone());
                    done_15 = block(async {
                        world
                            .call(
                                &item(world, &result, &text("errors")).await?,
                                "append",
                                Args::new([{
                                    let mut shown_18 = String::new();
                                    shown_18.push_str("aggregate rowid bounds: ");
                                    shown_18 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_18)
                                }]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            } else if matches!(done_15, Ok(Flow::Next)) {
                done_15 = block(async {
                    let mut each_19 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:zip",
                            Args::new([Val::tuple([text("low"), text("high")]), aggregate.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_20) = each_19.next(world).await? {
                        let [part_21, part_22] = unpack(world, &thing_20).await?;
                        edge = part_21;
                        let value = part_22;
                        if (item(world, &rows, &edge).await?.is_none()) && !value.is_none() {
                            put_item(
                                world,
                                &rows,
                                &edge,
                                call(world, "builtins:int", Args::new([value.clone()])).await?,
                            )
                            .await?;
                            world
                                .call(
                                    &world
                                        .call(
                                            &result,
                                            "setdefault",
                                            Args::new([text("aggregate_edges"), list(vec![])]),
                                        )
                                        .await?,
                                    "append",
                                    Args::new([edge.clone()]),
                                )
                                .await?;
                        }
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
            done_15?;
        }
        if item(world, &rows, &text("low")).await?.is_none() {
            put_item(
                world,
                &rows,
                &text("low"),
                world
                    .look_up("persistence.sqlite.admin._recovery:_MIN_SQLITE_ROWID")
                    .await?,
            )
            .await?;
            world
                .call(
                    &item(world, &result, &text("fallback_edges")).await?,
                    "append",
                    Args::new([text("low")]),
                )
                .await?;
        }
        if item(world, &rows, &text("high")).await?.is_none() {
            put_item(
                world,
                &rows,
                &text("high"),
                world
                    .look_up("persistence.sqlite.admin._recovery:_MAX_SQLITE_ROWID")
                    .await?,
            )
            .await?;
            world
                .call(
                    &item(world, &result, &text("fallback_edges")).await?,
                    "append",
                    Args::new([text("high")]),
                )
                .await?;
        }
        world
            .call(&result, "update", Args::new([rows.clone()]))
            .await?;
        if world
            .is_true(&item(world, &result, &text("fallback_edges")).await?)
            .await?
        {
            put_item(world, &result, &text("edge_probes"), list(vec![])).await?;
            let mut probe = Val::None;
            let mut each_23 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([text("high"), text("low")]),
                    Val::tuple([text("low"), text("high")]),
                ]),
            )
            .await?;
            while let Some(thing_24) = each_23.next(world).await? {
                let [part_25, part_26] = unpack(world, &thing_24).await?;
                edge = part_25;
                let anchor_edge = part_26;
                if contains(
                    world,
                    &item(world, &result, &text("fallback_edges")).await?,
                    &edge,
                )
                .await?
                {
                    probe = call(
                        world,
                        "persistence.sqlite.admin._recovery:_probe_populated_edge",
                        Args::new([source.clone(), table.clone()])
                            .with("edge", edge.clone())
                            .with(
                                "anchor",
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([item(world, &result, &anchor_edge).await?]),
                                )
                                .await?,
                            ),
                    )
                    .await?;
                    world
                        .call(
                            &item(world, &result, &text("edge_probes")).await?,
                            "append",
                            Args::new([probe.clone()]),
                        )
                        .await?;
                    if world
                        .is_true(&item(world, &probe, &text("capped")).await?)
                        .await?
                    {
                        put_item(
                            world,
                            &result,
                            &edge,
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &probe, &text("bound")).await?]),
                            )
                            .await?,
                        )
                        .await?;
                    }
                }
            }
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_probe_populated_edge`
fn probe_populated_edge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let table = locals.take("table");
        let edge = locals.take("edge");
        let anchor = locals.take("anchor");
        let ascending = Val::Bool(equal(world, &edge, &text("high")).await?);
        let comparison = if world.is_true(&ascending).await? {
            text(">")
        } else {
            text("<")
        };
        let probe_sql = {
            let mut shown_1 = String::new();
            shown_1.push_str("SELECT rowid FROM \"");
            shown_1 += &shown(world, &table, ' ', "").await?;
            shown_1.push_str("\" WHERE rowid ");
            shown_1 += &shown(world, &comparison, ' ', "").await?;
            shown_1.push_str(" ? ORDER BY rowid ");
            shown_1 += &shown(
                world,
                &if world.is_true(&ascending).await? {
                    text("ASC")
                } else {
                    text("DESC")
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" LIMIT 1");
            Val::from(shown_1)
        };
        let domain_limit = if world.is_true(&ascending).await? {
            world
                .look_up("persistence.sqlite.admin._recovery:_MAX_SQLITE_ROWID")
                .await?
        } else {
            world
                .look_up("persistence.sqlite.admin._recovery:_MIN_SQLITE_ROWID")
                .await?
        };
        let result = {
            let new_2 = NewDict::default();
            new_2.put(text("edge"), edge.clone());
            new_2.put(text("probes"), Val::Int(0));
            new_2.put(text("capped"), Val::Bool(false));
            new_2.done()
        };
        let mut position = anchor.clone();
        let mut span = Val::Int(1);
        let mut row = Val::None;
        loop {
            let candidate = if world.is_true(&ascending).await? {
                op(world, Op::Add, &position, &span).await?
            } else {
                op(world, Op::Sub, &position, &span).await?
            };
            if (world.is_true(&ascending).await?
                && (ordered(world, &candidate, &domain_limit, std::cmp::Ordering::is_ge).await?))
                || (!world.is_true(&ascending).await?
                    && (ordered(world, &candidate, &domain_limit, std::cmp::Ordering::is_le)
                        .await?))
            {
                put_item(world, &result, &text("bound"), domain_limit.clone()).await?;
                return Ok(result.clone());
            }
            let own_3 = result.clone();
            let index_4 = text("probes");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_3, &index_4).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_3, &index_4, new).await?;
            let mut done_5 = block(async {
                row = world
                    .call(
                        &world
                            .call(
                                &source,
                                "execute",
                                Args::new([probe_sql.clone(), Val::tuple([candidate.clone()])]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &world.look_up("sqlite3:DatabaseError").await?,
                )
                .await?
                {
                    done_5 = block(async {
                        span = change(world, Op::Mul, &span, &Val::Int(2)).await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if row.is_none() {
                world
                    .call(
                        &result,
                        "update",
                        Args::default()
                            .with("bound", candidate.clone())
                            .with("capped", Val::Bool(true)),
                    )
                    .await?;
                return Ok(result.clone());
            }
            position = call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?;
            span = change(world, Op::Mul, &span, &Val::Int(2)).await?;
        }
    })
}

/// `persistence.sqlite.admin._recovery:_RowidRangeSalvage.__init__`
fn rowid_range_salvage_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let destination = locals.take("destination");
        let table = locals.take("table");
        let columns = locals.take("columns");
        let chunk_size = locals.take("chunk_size");
        let progress_cb = locals.take("progress_cb");
        let source_rows = locals.take("source_rows");
        let insert_prefix = locals.take("insert_prefix");
        let row_filter = locals.take("row_filter");
        let result = locals.take("result");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([source.clone(), destination.clone(), table.clone()]),
        )
        .await?;
        world.set(&this, "source", part_1).await?;
        world.set(&this, "destination", part_2).await?;
        world.set(&this, "table", part_3).await?;
        let [part_4, part_5, part_6] = unpack(
            world,
            &Val::tuple([chunk_size.clone(), progress_cb.clone(), source_rows.clone()]),
        )
        .await?;
        world.set(&this, "chunk_size", part_4).await?;
        world.set(&this, "progress_cb", part_5).await?;
        world.set(&this, "source_rows", part_6).await?;
        let [part_7, part_8] =
            unpack(world, &Val::tuple([row_filter.clone(), result.clone()])).await?;
        world.set(&this, "row_filter", part_7).await?;
        world.set(&this, "result", part_8).await?;
        world
            .set(
                &this,
                "column_names",
                call(world, "builtins:tuple", Args::new([columns.clone()])).await?,
            )
            .await?;
        let [part_9, part_10] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.admin._recovery:_quoted_columns",
                Args::new([columns.clone()]),
            )
            .await?,
        )
        .await?;
        let quoted = part_9;
        let placeholders = part_10;
        world
            .set(&this, "select_sql", {
                let mut shown_11 = String::new();
                shown_11.push_str("SELECT rowid, ");
                shown_11 += &shown(world, &quoted, ' ', "").await?;
                shown_11.push_str(" FROM \"");
                shown_11 += &shown(world, &table, ' ', "").await?;
                shown_11.push_str("\" WHERE rowid BETWEEN ? AND ? ORDER BY rowid");
                Val::from(shown_11)
            })
            .await?;
        world
            .set(&this, "insert_sql", {
                let mut shown_12 = String::new();
                shown_12 += &shown(world, &insert_prefix, ' ', "").await?;
                shown_12.push_str(" INTO \"");
                shown_12 += &shown(world, &table, ' ', "").await?;
                shown_12.push_str("\" (");
                shown_12 += &shown(world, &quoted, ' ', "").await?;
                shown_12.push_str(") VALUES (");
                shown_12 += &shown(world, &placeholders, ' ', "").await?;
                shown_12.push_str(")");
                Val::from(shown_12)
            })
            .await?;
        world
            .set(&this, "exact_sql", {
                let mut shown_13 = String::new();
                shown_13.push_str("SELECT ");
                shown_13 += &shown(world, &quoted, ' ', "").await?;
                shown_13.push_str(" FROM \"");
                shown_13 += &shown(world, &table, ' ', "").await?;
                shown_13.push_str("\" WHERE rowid = ?");
                Val::from(shown_13)
            })
            .await?;
        world
            .set(&this, "stopped_at_query_limit", Val::Bool(false))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_RowidRangeSalvage._keep`
fn rowid_range_salvage_keep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let values = locals.take("values");
        Ok(if world.get(&this, "row_filter").await?.is_none() {
            values.clone()
        } else {
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &values).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let r = thing_3;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &this,
                                    "row_filter",
                                    Args::new([r.clone(), world.get(&this, "column_names").await?]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(r.clone());
                }
                all_1
            })
        })
    })
}

/// `persistence.sqlite.admin._recovery:_RowidRangeSalvage._skip`
fn rowid_range_salvage_skip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let low = locals.take("low");
        let high = locals.take("high");
        let error = locals.take("error");
        call(
            world,
            "persistence.sqlite.admin._recovery:_append_skipped_range",
            Args::new([
                item(
                    world,
                    &world.get(&this, "result").await?,
                    &text("skipped_rowid_ranges"),
                )
                .await?,
                low.clone(),
                high.clone(),
                error.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_RowidRangeSalvage.recover_exact_rowid`
fn rowid_range_salvage_recover_exact_rowid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let rowid = locals.take("rowid");
        let result = world.get(&this, "result").await?;
        let own_1 = result.clone();
        let index_2 = text("range_queries");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_1, &index_2).await?,
            &Val::Int(1),
        )
        .await?;
        put_item(world, &own_1, &index_2, new).await?;
        let mut row = Val::None;
        let mut done_3 = block(async {
            row = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "source").await?,
                            "execute",
                            Args::new([
                                world.get(&this, "exact_sql").await?,
                                Val::tuple([rowid.clone()]),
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
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if row.is_none() {
            return Ok(Val::Bool(true));
        }
        let value = call(world, "builtins:tuple", Args::new([row.clone()])).await?;
        if !(world
            .is_true(
                &world
                    .call(&this, "_keep", Args::new([list(vec![value.clone()])]))
                    .await?,
            )
            .await?)
        {
            let own_5 = result.clone();
            let index_6 = text("excluded_rows");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_5, &index_6).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_5, &index_6, new).await?;
            return Ok(Val::Bool(true));
        }
        let mut done_7 = block(async {
            let scope_8 = call(
                world,
                "persistence.sqlite.admin._recovery:_immediate_transaction",
                Args::new([world.get(&this, "destination").await?]),
            )
            .await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                world
                    .call(
                        &world.get(&this, "destination").await?,
                        "execute",
                        Args::new([world.get(&this, "insert_sql").await?, value.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_8, done_9).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_7 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &world.look_up("sqlite3:IntegrityError").await?,
            )
            .await?
            {
                let exc = Val::from(error_10.clone());
                done_7 = block(async {
                    let own_11 = result.clone();
                    let index_12 = text("destination_rejected_rows");
                    let new = change(
                        world,
                        Op::Add,
                        &item(world, &own_11, &index_12).await?,
                        &Val::Int(1),
                    )
                    .await?;
                    put_item(world, &own_11, &index_12, new).await?;
                    world
                        .call(
                            &this,
                            "_skip",
                            Args::new([rowid.clone(), rowid.clone(), {
                                let mut shown_13 = String::new();
                                shown_13.push_str("destination constraint rejected row: ");
                                shown_13 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_13)
                            }]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let own_14 = result.clone();
        let index_15 = text("copied_rows");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_14, &index_15).await?,
            &Val::Int(1),
        )
        .await?;
        put_item(world, &own_14, &index_15, new).await?;
        let own_16 = result.clone();
        let index_17 = text("exact_lookup_recovered");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_16, &index_17).await?,
            &Val::Int(1),
        )
        .await?;
        put_item(world, &own_16, &index_17, new).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.admin._recovery:_RowidRangeSalvage.copy_range`
fn rowid_range_salvage_copy_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let low = locals.take("low");
        let high = locals.take("high");
        let result = world.get(&this, "result").await?;
        if ordered(world, &low, &high, std::cmp::Ordering::is_gt).await? {
            return Ok(Val::None);
        }
        if ordered(
            world,
            &item(world, &result, &text("range_queries")).await?,
            &world
                .look_up("persistence.sqlite.admin._recovery:_MAX_SALVAGE_RANGE_QUERIES")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .set(&this, "stopped_at_query_limit", Val::Bool(true))
                .await?;
            world
                .call(
                    &this,
                    "_skip",
                    Args::new([
                        low.clone(),
                        high.clone(),
                        text("salvage range query limit reached"),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let own_1 = result.clone();
        let index_2 = text("range_queries");
        let new = change(
            world,
            Op::Add,
            &item(world, &own_1, &index_2).await?,
            &Val::Int(1),
        )
        .await?;
        put_item(world, &own_1, &index_2, new).await?;
        let mut last_committed_rowid = Val::None;
        let mut done_3 = block(async {
            let cursor = world
                .call(
                    &world.get(&this, "source").await?,
                    "execute",
                    Args::new([
                        world.get(&this, "select_sql").await?,
                        Val::tuple([low.clone(), high.clone()]),
                    ]),
                )
                .await?;
            loop {
                let fetched = world
                    .call(
                        &cursor,
                        "fetchmany",
                        Args::new([world.get(&this, "chunk_size").await?]),
                    )
                    .await?;
                if !world.is_true(&fetched).await? {
                    return Ok(Flow::Return(Val::None));
                }
                let values = list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &fetched).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let row = thing_6;
                        all_4.push(
                            call(
                                world,
                                "builtins:tuple",
                                Args::new([item(
                                    world,
                                    &row,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?]),
                            )
                            .await?,
                        );
                    }
                    all_4
                });
                let included = world
                    .call(&this, "_keep", Args::new([values.clone()]))
                    .await?;
                if world.is_true(&included).await? {
                    let scope_7 = call(
                        world,
                        "persistence.sqlite.admin._recovery:_immediate_transaction",
                        Args::new([world.get(&this, "destination").await?]),
                    )
                    .await?;
                    enter(world, &scope_7).await?;
                    let done_8 = block(async {
                        world
                            .call(
                                &world.get(&this, "destination").await?,
                                "executemany",
                                Args::new([
                                    world.get(&this, "insert_sql").await?,
                                    included.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    leave(world, &scope_7, done_8).await?;
                }
                let own_9 = result.clone();
                let index_10 = text("copied_rows");
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_9, &index_10).await?,
                    &call(world, "builtins:len", Args::new([included.clone()])).await?,
                )
                .await?;
                put_item(world, &own_9, &index_10, new).await?;
                let own_11 = result.clone();
                let index_12 = text("excluded_rows");
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_11, &index_12).await?,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([values.clone()])).await?,
                        &call(world, "builtins:len", Args::new([included.clone()])).await?,
                    )
                    .await?,
                )
                .await?;
                put_item(world, &own_11, &index_12, new).await?;
                last_committed_rowid = call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &item(world, &fetched, &Val::Int(-1)).await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?;
                if !world.get(&this, "progress_cb").await?.is_none() {
                    world
                        .call(
                            &this,
                            "progress_cb",
                            Args::new([{
                                let new_13 = NewDict::default();
                                new_13.put(text("table"), world.get(&this, "table").await?);
                                new_13.put(
                                    text("copied_rows"),
                                    item(world, &result, &text("copied_rows")).await?,
                                );
                                new_13.put(
                                    text("source_rows"),
                                    world.get(&this, "source_rows").await?,
                                );
                                new_13.put(
                                    text("skipped_ranges"),
                                    call(
                                        world,
                                        "builtins:len",
                                        Args::new([item(
                                            world,
                                            &result,
                                            &text("skipped_rowid_ranges"),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                );
                                new_13.done()
                            }]),
                        )
                        .await?;
                }
            }
        })
        .await;
        if let Err(error_14) = &done_3 {
            let error_14 = error_14.clone();
            if takes(
                world,
                &error_14,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_14.clone());
                done_3 = block(async {
                    let retry_low = if !last_committed_rowid.is_none() {
                        op(world, Op::Add, &last_committed_rowid, &Val::Int(1)).await?
                    } else {
                        low.clone()
                    };
                    if ordered(world, &retry_low, &high, std::cmp::Ordering::is_gt).await? {
                        return Ok(Flow::Return(Val::None));
                    }
                    if equal(world, &retry_low, &high).await? {
                        if !(world
                            .is_true(
                                &world
                                    .call(
                                        &this,
                                        "recover_exact_rowid",
                                        Args::new([retry_low.clone()]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            world
                                .call(
                                    &this,
                                    "_skip",
                                    Args::new([
                                        retry_low.clone(),
                                        high.clone(),
                                        call(world, "builtins:str", Args::new([exc.clone()]))
                                            .await?,
                                    ]),
                                )
                                .await?;
                        }
                        return Ok(Flow::Return(Val::None));
                    }
                    let midpoint = op(
                        world,
                        Op::Add,
                        &retry_low,
                        &op(
                            world,
                            Op::Floor,
                            &op(world, Op::Sub, &high, &retry_low).await?,
                            &Val::Int(2),
                        )
                        .await?,
                    )
                    .await?;
                    world
                        .call(
                            &this,
                            "copy_range",
                            Args::new([retry_low.clone(), midpoint.clone()]),
                        )
                        .await?;
                    world
                        .call(
                            &this,
                            "copy_range",
                            Args::new([
                                op(world, Op::Add, &midpoint, &Val::Int(1)).await?,
                                high.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_copy_table_salvage`
fn copy_table_salvage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let destination = locals.take("destination");
        let table = locals.take("table");
        let chunk_size = locals.take("chunk_size");
        let progress_cb = locals.take("progress_cb");
        let source_rows = locals.take("source_rows");
        let insert_prefix = locals.take("insert_prefix");
        let row_filter = locals.take("row_filter");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("mode"), text("rowid_range_salvage"));
            new_1.put(text("source_rows"), source_rows.clone());
            new_1.put(text("copied_rows"), Val::Int(0));
            new_1.put(text("excluded_rows"), Val::Int(0));
            new_1.put(text("columns"), list(vec![]));
            new_1.put(text("range_queries"), Val::Int(0));
            new_1.put(text("exact_lookup_recovered"), Val::Int(0));
            new_1.put(text("destination_rejected_rows"), Val::Int(0));
            new_1.put(text("skipped_rowid_ranges"), list(vec![]));
            new_1.done()
        };
        let columns = call(
            world,
            "persistence.sqlite.admin._recovery:_compatible_columns",
            Args::new([
                source.clone(),
                destination.clone(),
                table.clone(),
                result.clone(),
            ]),
        )
        .await?;
        if columns.is_none() {
            return Ok(result.clone());
        }
        let bounds = call(
            world,
            "persistence.sqlite.admin._recovery:_salvage_rowid_bounds",
            Args::new([source.clone(), table.clone()]),
        )
        .await?;
        put_item(world, &result, &text("rowid_bounds"), bounds.clone()).await?;
        if world
            .is_true(
                &world
                    .call(&bounds, "get", Args::new([text("empty")]))
                    .await?,
            )
            .await?
        {
            put_item(world, &result, &text("status"), text("complete")).await?;
            return Ok(result.clone());
        }
        if (world
            .call(&bounds, "get", Args::new([text("low")]))
            .await?
            .is_none())
            || (world
                .call(&bounds, "get", Args::new([text("high")]))
                .await?
                .is_none())
        {
            let details = world
                .call(
                    &text("; "),
                    "join",
                    Args::new([{
                        let first_2 = world
                            .call(&bounds, "get", Args::new([text("errors")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            list(vec![])
                        }
                    }]),
                )
                .await?;
            put_item(world, &result, &text("status"), text("failed")).await?;
            put_item(
                world,
                &result,
                &text("error"),
                op(
                    world,
                    Op::Add,
                    &text("could not determine a rowid range for salvage"),
                    &if world.is_true(&details).await? {
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str(": ");
                            shown_3 += &shown(world, &details, ' ', "").await?;
                            Val::from(shown_3)
                        }
                    } else {
                        text("")
                    },
                )
                .await?,
            )
            .await?;
            return Ok(result.clone());
        }
        let salvage = call(
            world,
            "persistence.sqlite.admin._recovery:_RowidRangeSalvage",
            Args::new([
                source.clone(),
                destination.clone(),
                table.clone(),
                columns.clone(),
            ])
            .with("chunk_size", chunk_size.clone())
            .with("progress_cb", progress_cb.clone())
            .with("source_rows", source_rows.clone())
            .with("insert_prefix", insert_prefix.clone())
            .with("row_filter", row_filter.clone())
            .with("result", result.clone()),
        )
        .await?;
        world
            .call(
                &salvage,
                "copy_range",
                Args::new([
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &bounds, &text("low")).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &bounds, &text("high")).await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        let skipped_ranges = item(world, &result, &text("skipped_rowid_ranges")).await?;
        put_item(
            world,
            &result,
            &text("skipped_rowid_span"),
            call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &skipped_ranges).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let item_ = thing_6;
                        all_4.push(
                            op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Sub,
                                    &item(world, &item_, &text("high")).await?,
                                    &item(world, &item_, &text("low")).await?,
                                )
                                .await?,
                                &Val::Int(1),
                            )
                            .await?,
                        );
                    }
                    all_4
                })]),
            )
            .await?,
        )
        .await?;
        put_item(
            world,
            &result,
            &text("query_limit_reached"),
            world.get(&salvage, "stopped_at_query_limit").await?,
        )
        .await?;
        if world.is_true(&skipped_ranges).await? {
            put_item(
                world,
                &result,
                &text("status"),
                if world
                    .is_true(&item(world, &result, &text("copied_rows")).await?)
                    .await?
                {
                    text("partial")
                } else {
                    text("failed")
                },
            )
            .await?;
            put_item(world, &result, &text("error"), {
                let mut shown_7 = String::new();
                shown_7 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([skipped_ranges.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(" rowid range(s) skipped");
                Val::from(shown_7)
            })
            .await?;
        } else if !source_rows.is_none()
            && (!equal(
                world,
                &op(
                    world,
                    Op::Add,
                    &item(world, &result, &text("copied_rows")).await?,
                    &item(world, &result, &text("excluded_rows")).await?,
                )
                .await?,
                &source_rows,
            )
            .await?)
        {
            put_item(world, &result, &text("status"), text("partial")).await?;
            let [part_8, part_9] = unpack(
                world,
                &Val::tuple([
                    item(world, &result, &text("copied_rows")).await?,
                    item(world, &result, &text("excluded_rows")).await?,
                ]),
            )
            .await?;
            let copied = part_8;
            let excluded = part_9;
            put_item(world, &result, &text("error"), {
                let mut shown_10 = String::new();
                shown_10.push_str("copied ");
                shown_10 += &shown(world, &copied, ' ', "").await?;
                shown_10.push_str(" and excluded ");
                shown_10 += &shown(world, &excluded, ' ', "").await?;
                shown_10.push_str(" of ");
                shown_10 += &shown(world, &source_rows, ' ', "").await?;
                shown_10.push_str(" source rows");
                Val::from(shown_10)
            })
            .await?;
        } else {
            put_item(world, &result, &text("status"), text("complete")).await?;
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_state_meta_result`
fn state_meta_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_rows = locals.take("source_rows");
        let extra = locals.take("extra");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("source_meta_rows"), source_rows.clone());
            new_1.put(text("copied_rows"), Val::Int(0));
            new_1.put(text("columns"), list(vec![text("key"), text("value")]));
            new_1.put(
                text("excluded_keys"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .look_up("persistence.sqlite.admin._recovery:_GENERATED_META_KEYS")
                        .await?]),
                )
                .await?,
            );
            new_1.all(&extra, world).await?;
            new_1.done()
        })
    })
}

/// `persistence.sqlite.admin._recovery:_state_meta_precheck`
fn state_meta_precheck(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let destination = locals.take("destination");
        let source_rows = locals.take("source_rows");
        let salvage = locals.take("salvage");
        let extra = if world.is_true(&salvage).await? {
            {
                let new_1 = NewDict::default();
                new_1.put(text("mode"), text("rowid_range_salvage"));
                new_1.done()
            }
        } else {
            NewDict::default().done()
        };
        let source_columns = call(
            world,
            "persistence.sqlite.admin._recovery:_table_columns",
            Args::new([source.clone(), text("state_meta")]),
        )
        .await?;
        let mut error = Val::None;
        if !(world
            .is_true(
                &world
                    .call(
                        &set(world, vec![text("key"), text("value")]).await?,
                        "issubset",
                        Args::new([source_columns.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            if world.is_true(&salvage).await? && world.is_true(&source_columns).await? {
                let found = {
                    let first_2 = world
                        .call(&text(", "), "join", Args::new([source_columns.clone()]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("none")
                    }
                };
                error = {
                    let mut shown_3 = String::new();
                    shown_3.push_str(
                        "source state_meta exists but is missing the key/value columns (found: ",
                    );
                    shown_3 += &shown(world, &found, ' ', "").await?;
                    shown_3.push_str(")");
                    Val::from(shown_3)
                };
                return call(
                    world,
                    "persistence.sqlite.admin._recovery:_state_meta_result",
                    Args::new([source_rows.clone()])
                        .all_named(&extra, world)
                        .await?
                        .with("status", text("failed"))
                        .with("error", error.clone()),
                )
                .await;
            }
            return call(
                world,
                "persistence.sqlite.admin._recovery:_state_meta_result",
                Args::new([source_rows.clone()])
                    .all_named(&extra, world)
                    .await?
                    .with("status", text("missing")),
            )
            .await;
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &set(world, vec![text("key"), text("value")]).await?,
                        "issubset",
                        Args::new([call(
                            world,
                            "persistence.sqlite.admin._recovery:_table_columns",
                            Args::new([destination.clone(), text("state_meta")]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            error = text("destination state_meta schema is incomplete");
            return call(
                world,
                "persistence.sqlite.admin._recovery:_state_meta_result",
                Args::new([source_rows.clone()])
                    .all_named(&extra, world)
                    .await?
                    .with("status", text("failed"))
                    .with("error", error.clone()),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_copy_state_meta`
fn copy_state_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let destination = locals.take("destination");
        let salvage = locals.take("salvage");
        let chunk_size = locals.take("chunk_size");
        let progress_cb = locals.take("progress_cb");
        let source_rows = locals.take("source_rows");
        let problem = call(
            world,
            "persistence.sqlite.admin._recovery:_state_meta_precheck",
            Args::new([source.clone(), destination.clone(), source_rows.clone()])
                .with("salvage", salvage.clone()),
        )
        .await?;
        if !problem.is_none() {
            return Ok(problem.clone());
        }
        if world.is_true(&salvage).await? {
            let keep_user_meta = world.closure(
                "persistence.sqlite.admin._recovery:_copy_state_meta.<locals>.keep_user_meta",
                &[],
                copy_state_meta_keep_user_meta,
                vec![
                    Param {
                        name: "row",
                        kind: "",
                        default: None,
                    },
                    Param {
                        name: "columns",
                        kind: "",
                        default: None,
                    },
                ],
                &[],
            );
            let result = call(
                world,
                "persistence.sqlite.admin._recovery:_copy_table_salvage",
                Args::new([source.clone(), destination.clone(), text("state_meta")])
                    .with("chunk_size", chunk_size.clone())
                    .with("progress_cb", progress_cb.clone())
                    .with("source_rows", source_rows.clone())
                    .with("insert_prefix", text("INSERT OR REPLACE"))
                    .with("row_filter", keep_user_meta.clone()),
            )
            .await?;
            put_item(
                world,
                &result,
                &text("source_meta_rows"),
                world
                    .call(&result, "pop", Args::new([text("source_rows")]))
                    .await?,
            )
            .await?;
            put_item(
                world,
                &result,
                &text("excluded_keys"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .look_up("persistence.sqlite.admin._recovery:_GENERATED_META_KEYS")
                        .await?]),
                )
                .await?,
            )
            .await?;
            return Ok(result.clone());
        }
        let placeholders = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .look_up("persistence.sqlite.admin._recovery:_GENERATED_META_KEYS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        let params = call(
            world,
            "builtins:tuple",
            Args::new([world
                .look_up("persistence.sqlite.admin._recovery:_GENERATED_META_KEYS")
                .await?]),
        )
        .await?;
        let mut filtered_source_rows = Val::None;
        let mut done_4 = block(async {
filtered_source_rows = call(world, "builtins:int", Args::new([item(world, &world.call(&world.call(&source, "execute", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("SELECT COUNT(*) FROM state_meta WHERE key NOT IN (");
shown_5 += &shown(world, &placeholders, ' ', "").await?;
shown_5.push_str(")");
Val::from(shown_5) }, params.clone()])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_6) = &done_4 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                done_4 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_4?;
        call(
            world,
            "persistence.sqlite.admin._recovery:_copy_rows",
            Args::new([
                source.clone(),
                destination.clone(),
                {
                    let mut shown_7 = String::new();
                    shown_7.push_str("SELECT key, value FROM state_meta WHERE key NOT IN (");
                    shown_7 += &shown(world, &placeholders, ' ', "").await?;
                    shown_7.push_str(")");
                    Val::from(shown_7)
                },
                params.clone(),
                text("INSERT OR REPLACE INTO state_meta(key, value) VALUES (?, ?)"),
            ])
            .with("table", text("state_meta"))
            .with("chunk_size", chunk_size.clone())
            .with("progress_cb", progress_cb.clone())
            .with("expected_rows", filtered_source_rows.clone())
            .with(
                "result",
                call(
                    world,
                    "persistence.sqlite.admin._recovery:_state_meta_result",
                    Args::new([source_rows.clone()]),
                )
                .await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.admin._recovery:_copy_state_meta.<locals>.keep_user_meta`
fn copy_state_meta_keep_user_meta(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let columns = locals.take("columns");
        Ok(Val::Bool(
            !contains(
                world,
                &world
                    .look_up("persistence.sqlite.admin._recovery:_GENERATED_META_KEYS")
                    .await?,
                &call(
                    world,
                    "builtins:str",
                    Args::new([item(
                        world,
                        &row,
                        &world
                            .call(&columns, "index", Args::new([text("key")]))
                            .await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.admin._recovery:_placeholder_titles`
fn placeholder_titles(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let destination = locals.take("destination");
        let prefix = locals.take("prefix");
        let mut sequence = Val::Int(1);
        loop {
            let title = {
                let mut shown_1 = String::new();
                shown_1.push_str("[");
                shown_1 += &shown(world, &prefix, ' ', "").await?;
                shown_1.push_str(" ");
                shown_1 += &shown(world, &sequence, ' ', "").await?;
                shown_1.push_str("] session metadata was unreadable");
                Val::from(shown_1)
            };
            sequence = change(world, Op::Add, &sequence, &Val::Int(1)).await?;
            if world
                .call(
                    &world
                        .call(
                            &destination,
                            "execute",
                            Args::new([
                                text("SELECT 1 FROM sessions WHERE title = ? LIMIT 1"),
                                Val::tuple([title.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none()
            {
                locals.give(title.clone()).await?;
            }
        }
    })
}

/// `persistence.sqlite.admin._recovery:_reconstruct_missing_sessions`
fn reconstruct_missing_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let destination = locals.take("destination");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("sessions_reconstructed"), Val::Int(0));
            new_1.put(text("messages_retained"), Val::Int(0));
            new_1.done()
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.admin._recovery:_table_columns",
                    Args::new([destination.clone(), text("sessions")]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._recovery:_table_columns",
                        Args::new([destination.clone(), text("messages")]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(result.clone());
        }
        let orphaned = world.call(&world.call(&destination, "execute", Args::new([text("SELECT m.session_id, MIN(m.timestamp), COUNT(*) FROM messages AS m WHERE m.session_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.id = m.session_id) GROUP BY m.session_id")])).await?, "fetchall", Args::default()).await?;
        if !world.is_true(&orphaned).await? {
            return Ok(result.clone());
        }
        let titles = call(
            world,
            "persistence.sqlite.admin._recovery:_placeholder_titles",
            Args::new([destination.clone(), text("recovered")]),
        )
        .await?;
        let mut each_2 = Each::of(world, &orphaned).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
            let session_id = part_4;
            let first_timestamp = part_5;
            let message_count = part_6;
            let started_at = if !first_timestamp.is_none() {
                call(
                    world,
                    "builtins:float",
                    Args::new([first_timestamp.clone()]),
                )
                .await?
            } else {
                Val::Float(0.0)
            };
            let title = call(world, "builtins:next", Args::new([titles.clone()])).await?;
            let cursor = world.call(&destination, "execute", Args::new([text("INSERT INTO sessions (id, source, started_at, title, message_count) VALUES (?, 'recovered', ?, ?, ?)"), Val::tuple([session_id.clone(), started_at.clone(), title.clone(), call(world, "builtins:int", Args::new([message_count.clone()])).await?])])).await?;
            if !equal(world, &world.get(&cursor, "rowcount").await?, &Val::Int(1)).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "sqlite3:IntegrityError",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("failed to reconstruct missing session ");
                            shown_7 += &shown(world, &session_id, 'r', "").await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let own_8 = result.clone();
            let index_9 = text("sessions_reconstructed");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_8, &index_9).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_8, &index_9, new).await?;
            let own_10 = result.clone();
            let index_11 = text("messages_retained");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_10, &index_11).await?,
                &call(world, "builtins:int", Args::new([message_count.clone()])).await?,
            )
            .await?;
            put_item(world, &own_10, &index_11, new).await?;
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_reconcile`
fn reconcile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let destination = locals.take("destination");
        let table = locals.take("table");
        let where_ = locals.take("where");
        let mutation = locals.take("mutation");
        let count = call(
            world,
            "builtins:int",
            Args::new([item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &destination,
                                "execute",
                                Args::new([{
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("SELECT COUNT(*) FROM \"");
                                    shown_1 += &shown(world, &table, ' ', "").await?;
                                    shown_1.push_str("\" WHERE ");
                                    shown_1 += &shown(world, &where_, ' ', "").await?;
                                    Val::from(shown_1)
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
        .await?;
        if world.is_true(&count).await? {
            world
                .call(
                    &destination,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &mutation, ' ', "").await?;
                        shown_2.push_str(" WHERE ");
                        shown_2 += &shown(world, &where_, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
        }
        Ok(count.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_cleanup_partial_orphans`
fn cleanup_partial_orphans(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let destination = locals.take("destination");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("session_prompt_refs_cleared"), Val::Int(0));
            new_1.put(text("system_prompts_removed"), Val::Int(0));
            new_1.put(text("sessions_parent_cleared"), Val::Int(0));
            new_1.put(text("sessions_reconstructed"), Val::Int(0));
            new_1.put(text("messages_retained"), Val::Int(0));
            new_1
                .all(
                    &{
                        let new_2 = NewDict::default();
                        let mut each_3 = Each::of(
                            world,
                            &world
                                .look_up("persistence.sqlite.admin._recovery:_DEPENDENT_TABLES")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let table_2 = thing_4;
                            new_2.put(
                                {
                                    let mut shown_5 = String::new();
                                    shown_5 += &shown(world, &table_2, ' ', "").await?;
                                    shown_5.push_str("_removed");
                                    Val::from(shown_5)
                                },
                                Val::Int(0),
                            );
                        }
                        new_2.done()
                    },
                    world,
                )
                .await?;
            new_1.done()
        };
        let scope_6 = call(
            world,
            "persistence.sqlite.admin._recovery:_immediate_transaction",
            Args::new([destination.clone()]),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
world.call(&result, "update", Args::new([call(world, "persistence.sqlite.admin._recovery:_reconstruct_missing_sessions", Args::new([destination.clone()])).await?])).await?;
put_item(world, &result, &text("sessions_parent_cleared"), call(world, "persistence.sqlite.admin._recovery:_reconcile", Args::new([destination.clone(), text("sessions"), text("parent_session_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sessions AS parent WHERE parent.id = sessions.parent_session_id)"), text("UPDATE sessions SET parent_session_id = NULL")])).await?).await?;
put_item(world, &result, &text("session_prompt_refs_cleared"), call(world, "persistence.sqlite.admin._recovery:_reconcile", Args::new([destination.clone(), text("sessions"), text("system_prompt_hash IS NOT NULL AND NOT EXISTS (SELECT 1 FROM system_prompts WHERE system_prompts.hash = sessions.system_prompt_hash)"), text("UPDATE sessions SET system_prompt_hash = NULL")])).await?).await?;
let own_8 = result.clone();
let index_9 = text("session_prompt_refs_cleared");
let new = change(world, Op::Add, &item(world, &own_8, &index_9).await?, &call(world, "persistence.sqlite.admin._recovery:_reconcile", Args::new([destination.clone(), text("sessions"), world.look_up("persistence.sqlite.admin._recovery:_DANGLING_TOOL_PIN").await?, text("UPDATE sessions SET tool_names = NULL")])).await?).await?;
put_item(world, &own_8, &index_9, new).await?;
put_item(world, &result, &text("system_prompts_removed"), call(world, "persistence.sqlite.admin._recovery:_reconcile", Args::new([destination.clone(), text("system_prompts"), text("NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.system_prompt_hash = system_prompts.hash) AND NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.tool_names = system_prompts.hash)"), text("DELETE FROM system_prompts")])).await?).await?;
let mut each_10 = Each::of(world, &world.look_up("persistence.sqlite.admin._recovery:_DEPENDENT_TABLES").await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let table = thing_11;
if world.is_true(&call(world, "persistence.sqlite.admin._recovery:_table_columns", Args::new([destination.clone(), table.clone()])).await?).await? {
let new_14 = call(world, "persistence.sqlite.admin._recovery:_reconcile", Args::new([destination.clone(), table.clone(), { let mut shown_12 = String::new();
shown_12.push_str("NOT EXISTS (SELECT 1 FROM sessions WHERE sessions.id = \"");
shown_12 += &shown(world, &table, ' ', "").await?;
shown_12.push_str("\".session_id)");
Val::from(shown_12) }, { let mut shown_13 = String::new();
shown_13.push_str("DELETE FROM \"");
shown_13 += &shown(world, &table, ' ', "").await?;
shown_13.push_str("\"");
Val::from(shown_13) }])).await?;
put_item(world, &result, &{ let mut shown_15 = String::new();
shown_15 += &shown(world, &table, ' ', "").await?;
shown_15.push_str("_removed");
Val::from(shown_15) }, new_14).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_6, done_7).await?;
        put_item(world, &result, &text("total_removed_or_relinked"), call(world, "builtins:sum", Args::new([list({ let mut all_16 = Vec::new();
let mut each_17 = Each::of(world, &Val::tuple({ let mut all_19 = Vec::new();
all_19.extend(world.items(&world.look_up("persistence.sqlite.admin._recovery:_RELINK_COUNTERS").await?).await?);
all_19.extend(world.items(&world.iterator(&list({ let mut all_20 = Vec::new();
let mut each_21 = Each::of(world, &world.look_up("persistence.sqlite.admin._recovery:_DEPENDENT_TABLES").await?).await?;
while let Some(thing_22) = each_21.next(world).await? {
let table_2 = thing_22;
all_20.push({ let mut shown_23 = String::new();
shown_23 += &shown(world, &table_2, ' ', "").await?;
shown_23.push_str("_removed");
Val::from(shown_23) });
}
all_20 })).await?).await?);
all_19 })).await?;
while let Some(thing_18) = each_17.next(world).await? {
let key = thing_18;
all_16.push(call(world, "builtins:int", Args::new([item(world, &result, &key).await?])).await?);
}
all_16 })])).await?).await?;
        Ok(result.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_verify_structure`
fn verify_structure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let verification = locals.take("verification");
        let errors = item(world, &verification, &text("errors")).await?;
        let integrity_rows = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("PRAGMA integrity_check")]),
                            )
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
                        "builtins:str",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                );
            }
            all_1
        });
        put_item(
            world,
            &verification,
            &text("integrity_check"),
            integrity_rows.clone(),
        )
        .await?;
        if !equal(world, &integrity_rows, &list(vec![text("ok")])).await? {
            world
                .call(
                    &errors,
                    "append",
                    Args::new([text("PRAGMA integrity_check did not return exactly 'ok'")]),
                )
                .await?;
        }
        let foreign_key_rows = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("PRAGMA foreign_key_check")]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                all_4.push(call(world, "builtins:list", Args::new([row.clone()])).await?);
            }
            all_4
        });
        put_item(
            world,
            &verification,
            &text("foreign_key_check"),
            foreign_key_rows.clone(),
        )
        .await?;
        if world.is_true(&foreign_key_rows).await? {
            world
                .call(
                    &errors,
                    "append",
                    Args::new([text("foreign key violations remain")]),
                )
                .await?;
        }
        put_item(
            world,
            &verification,
            &text("journal_mode"),
            call(
                world,
                "persistence.sqlite.admin._recovery:_journal_mode",
                Args::new([conn.clone()]),
            )
            .await?,
        )
        .await?;
        let schema_row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("SELECT version FROM schema_version LIMIT 1")]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        put_item(
            world,
            &verification,
            &text("schema_version"),
            if world.is_true(&schema_row).await? {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &schema_row, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                Val::None
            },
        )
        .await?;
        if !equal(
            world,
            &item(world, &verification, &text("schema_version")).await?,
            &world
                .look_up("persistence.sqlite.admin._recovery:SCHEMA_VERSION")
                .await?,
        )
        .await?
        {
            world
                .call(
                    &errors,
                    "append",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("schema version is ");
                        shown_7 += &shown(
                            world,
                            &item(world, &verification, &text("schema_version")).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_7.push_str(", expected ");
                        shown_7 += &shown(
                            world,
                            &world
                                .look_up("persistence.sqlite.admin._recovery:SCHEMA_VERSION")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_7)
                    }]),
                )
                .await?;
        }
        let mut meta = call(
            world,
            "builtins:dict",
            Args::new([world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text(
                                "SELECT key, value FROM state_meta WHERE key LIKE 'fts_%'",
                            )]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        meta = {
            let new_8 = NewDict::default();
            let mut each_9 =
                Each::of(world, &world.call(&meta, "items", Args::default()).await?).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let key = part_11;
                let value = part_12;
                new_8.put(
                    call(world, "builtins:str", Args::new([key.clone()])).await?,
                    value.clone(),
                );
            }
            new_8.done()
        };
        put_item(world, &verification, &text("fts_meta"), meta.clone()).await?;
        if !equal(
            world,
            &world
                .call(&meta, "get", Args::new([text("fts_storage_version")]))
                .await?,
            &call(
                world,
                "builtins:str",
                Args::new([world
                    .look_up("persistence.sqlite.admin._recovery:FTS_STORAGE_VERSION")
                    .await?]),
            )
            .await?,
        )
        .await?
        {
            world
                .call(
                    &errors,
                    "append",
                    Args::new([text("fresh FTS storage version was not established")]),
                )
                .await?;
        }
        let pending_keys = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_13 = Vec::new();
                let mut each_14 = Each::of(
                    world,
                    &world
                        .look_up("persistence.sqlite.admin._recovery:_GENERATED_META_KEYS")
                        .await?,
                )
                .await?;
                while let Some(thing_15) = each_14.next(world).await? {
                    let key = thing_15;
                    if !(world
                        .is_true(
                            &world
                                .call(&key, "startswith", Args::new([text("fts_")]))
                                .await?,
                        )
                        .await?
                        && (!equal(world, &key, &text("fts_storage_version")).await?)
                        && (contains(world, &meta, &key).await?))
                    {
                        continue;
                    }
                    all_13.push(key.clone());
                }
                all_13
            })]),
        )
        .await?;
        put_item(
            world,
            &verification,
            &text("pending_fts_keys"),
            pending_keys.clone(),
        )
        .await?;
        if world.is_true(&pending_keys).await? {
            world
                .call(
                    &errors,
                    "append",
                    Args::new([text(
                        "derived FTS transition markers remain in the recovered database",
                    )]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_verify_fts_indexes`
fn verify_fts_indexes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let verification = locals.take("verification");
        let fts_checks = NewDict::default().done();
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
                        "persistence.sqlite.admin._recovery:_table_columns",
                        Args::new([conn.clone(), table.clone()]),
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
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("INSERT INTO \"");
                            shown_4 += &shown(world, &table, ' ', "").await?;
                            shown_4.push_str("\" (\"");
                            shown_4 += &shown(world, &table, ' ', "").await?;
                            shown_4.push_str("\") VALUES ('integrity-check')");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([{
                                    let mut shown_5 = String::new();
                                    shown_5.push_str("SELECT 1 FROM \"");
                                    shown_5 += &shown(world, &table, ' ', "").await?;
                                    shown_5.push_str("\" WHERE \"");
                                    shown_5 += &shown(world, &table, ' ', "").await?;
                                    shown_5.push_str("\" MATCH '\"\"' LIMIT 1");
                                    Val::from(shown_5)
                                }]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                put_item(world, &fts_checks, &table, text("ok")).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &world.look_up("sqlite3:DatabaseError").await?,
                )
                .await?
                {
                    exc = Val::from(error_6.clone());
                    done_3 = block(async {
                        put_item(
                            world,
                            &fts_checks,
                            &table,
                            call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        )
                        .await?;
                        world
                            .call(
                                &item(world, &verification, &text("errors")).await?,
                                "append",
                                Args::new([{
                                    let mut shown_7 = String::new();
                                    shown_7 += &shown(world, &table, ' ', "").await?;
                                    shown_7.push_str(" integrity check failed: ");
                                    shown_7 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_7)
                                }]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_3?;
        }
        put_item(
            world,
            &verification,
            &text("fts_checks"),
            fts_checks.clone(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_verify_row_counts`
fn verify_row_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let verification = locals.shared("verification");
        let expected_counts = locals.take("expected_counts");
        let copy_report = locals.take("copy_report");
        let allow_partial = locals.take("allow_partial");
        let orphan_cleanup = locals.take("orphan_cleanup");
        let flag = world.closure(
            "persistence.sqlite.admin._recovery:_verify_row_counts.<locals>.flag",
            &[],
            verify_row_counts_flag,
            vec![
                Param {
                    name: "message",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "soft",
                    kind: "=",
                    default: None,
                },
            ],
            &[("verification", &verification)],
        );
        let counts = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("persistence.sqlite.admin._recovery:_INVENTORY_TABLES")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let table_2 = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.admin._recovery:_table_columns",
                            Args::new([conn.clone(), table_2.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                new_1.put(
                    table_2.clone(),
                    call(
                        world,
                        "persistence.sqlite.admin._recovery:_count_rows",
                        Args::new([conn.clone(), table_2.clone()]),
                    )
                    .await?,
                );
            }
            new_1.done()
        };
        let new_4 = counts.clone();
        put_item(world, &verification.get(), &text("table_counts"), new_4).await?;
        let mut table = Val::None;
        let mut each_5 = Each::of(
            world,
            &Val::tuple({
                let mut all_7 = Vec::new();
                all_7.push(text("sessions"));
                all_7.push(text("messages"));
                all_7.extend(
                    world
                        .items(
                            &world
                                .look_up("persistence.sqlite.admin._recovery:_AUXILIARY_TABLES")
                                .await?,
                        )
                        .await?,
                );
                all_7
            }),
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            table = thing_6;
            let expected = world
                .call(&expected_counts, "get", Args::new([table.clone()]))
                .await?;
            if !expected.is_none()
                && (!equal(
                    world,
                    &world
                        .call(&counts, "get", Args::new([table.clone()]))
                        .await?,
                    &expected,
                )
                .await?)
            {
                world
                    .call(
                        &flag,
                        "__call__",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8 += &shown(world, &table, ' ', "").await?;
                            shown_8.push_str(" count is ");
                            shown_8 += &shown(
                                world,
                                &world
                                    .call(&counts, "get", Args::new([table.clone()]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_8.push_str(", expected ");
                            shown_8 += &shown(world, &expected, ' ', "").await?;
                            Val::from(shown_8)
                        }])
                        .with("soft", allow_partial.clone()),
                    )
                    .await?;
            }
        }
        let cleanup = {
            let first_9 = orphan_cleanup.clone();
            if world.is_true(&first_9).await? {
                first_9
            } else {
                NewDict::default().done()
            }
        };
        let rebuilt_sessions = call(
            world,
            "builtins:int",
            Args::new([{
                let first_10 = world
                    .call(&cleanup, "get", Args::new([text("sessions_reconstructed")]))
                    .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        let retained_messages = call(
            world,
            "builtins:int",
            Args::new([{
                let first_11 = world
                    .call(&cleanup, "get", Args::new([text("messages_retained")]))
                    .await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        let removed_messages = call(
            world,
            "builtins:int",
            Args::new([{
                let first_12 = world
                    .call(&cleanup, "get", Args::new([text("messages_removed")]))
                    .await?;
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        let sessions_fully_reconstructed = call(
            world,
            "builtins:bool",
            Args::new([Val::Bool(
                (ordered(
                    world,
                    &rebuilt_sessions,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                    && (equal(
                        world,
                        &world
                            .call(&counts, "get", Args::new([text("sessions")]))
                            .await?,
                        &rebuilt_sessions,
                    )
                    .await?)
                    && (equal(
                        world,
                        &world
                            .call(&counts, "get", Args::new([text("messages")]))
                            .await?,
                        &retained_messages,
                    )
                    .await?)
                    && (equal(world, &removed_messages, &Val::Int(0)).await?),
            )]),
        )
        .await?;
        let mut each_13 = Each::of(
            world,
            &world.call(&copy_report, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15, part_16] = unpack(world, &thing_14).await?;
            table = part_15;
            let table_report = part_16;
            let status = world
                .call(&table_report, "get", Args::new([text("status")]))
                .await?;
            if !contains(
                world,
                &set(world, vec![text("failed"), text("partial")]).await?,
                &status,
            )
            .await?
            {
                continue;
            }
            let tolerable = {
                let first_19 = Val::Bool(equal(world, &status, &text("partial")).await?);
                if world.is_true(&first_19).await? {
                    first_19
                } else {
                    {
                        let first_18 = Val::Bool(
                            !contains(
                                world,
                                &set(world, vec![text("sessions"), text("messages")]).await?,
                                &table,
                            )
                            .await?,
                        );
                        if world.is_true(&first_18).await? {
                            first_18
                        } else {
                            {
                                let first_17 =
                                    Val::Bool(equal(world, &table, &text("sessions")).await?);
                                if world.is_true(&first_17).await? {
                                    sessions_fully_reconstructed.clone()
                                } else {
                                    first_17
                                }
                            }
                        }
                    }
                }
            };
            world
                .call(
                    &flag,
                    "__call__",
                    Args::new([{
                        let mut shown_20 = String::new();
                        shown_20 += &shown(world, &table, ' ', "").await?;
                        shown_20.push_str(" copy status is ");
                        shown_20 += &shown(world, &status, ' ', "").await?;
                        Val::from(shown_20)
                    }])
                    .with("soft", {
                        let first_21 = allow_partial.clone();
                        if world.is_true(&first_21).await? {
                            tolerable.clone()
                        } else {
                            first_21
                        }
                    }),
                )
                .await?;
        }
        if world.is_true(&orphan_cleanup).await? {
            let orphan_count = call(
                world,
                "builtins:int",
                Args::new([{
                    let first_22 = world
                        .call(
                            &orphan_cleanup,
                            "get",
                            Args::new([text("total_removed_or_relinked")]),
                        )
                        .await?;
                    if world.is_true(&first_22).await? {
                        first_22
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?;
            if world.is_true(&orphan_count).await? {
                world
                    .call(
                        &flag,
                        "__call__",
                        Args::new([{
                            let mut shown_23 = String::new();
                            shown_23 += &shown(world, &orphan_count, ' ', "").await?;
                            shown_23.push_str(" orphaned reference(s) were removed or relinked");
                            Val::from(shown_23)
                        }])
                        .with("soft", Val::Bool(true)),
                    )
                    .await?;
            }
            if world.is_true(&rebuilt_sessions).await? {
                world.call(&flag, "__call__", Args::new([{ let mut shown_24 = String::new();
shown_24 += &shown(world, &rebuilt_sessions, ' ', "").await?;
shown_24.push_str(" session(s) could not be salvaged and were reconstructed as placeholders to retain ");
shown_24 += &shown(world, &retained_messages, ' ', "").await?;
shown_24.push_str(" message(s); their metadata (title, model, timestamps, cost) is lost");
Val::from(shown_24) }]).with("soft", Val::Bool(true))).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_verify_row_counts.<locals>.flag`
fn verify_row_counts_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let soft = locals.take("soft");
        let verification = locals.shared("verification");
        if world.is_true(&soft).await? {
            world
                .call(
                    &item(world, &verification.get(), &text("warnings")).await?,
                    "append",
                    Args::new([message.clone()]),
                )
                .await?;
            let new_1 = Val::Bool(true);
            put_item(world, &verification.get(), &text("loss_detected"), new_1).await?;
        } else {
            world
                .call(
                    &item(world, &verification.get(), &text("errors")).await?,
                    "append",
                    Args::new([message.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_verify_recovered_database`
fn verify_recovered_database(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let output = locals.take("output");
        let expected_counts = locals.take("expected_counts");
        let copy_report = locals.take("copy_report");
        let allow_partial = locals.take("allow_partial");
        let orphan_cleanup = locals.take("orphan_cleanup");
        let verification = {
            let new_1 = NewDict::default();
            new_1.put(text("errors"), list(vec![]));
            new_1.put(text("warnings"), list(vec![]));
            new_1.put(text("loss_detected"), Val::Bool(false));
            new_1.done()
        };
        let open_error = call(
            world,
            "persistence.sqlite.admin._recovery:_db_opens_cleanly",
            Args::new([output.clone()]),
        )
        .await?;
        put_item(
            world,
            &verification,
            &text("opens_cleanly"),
            Val::Bool(open_error.is_none()),
        )
        .await?;
        if !open_error.is_none() {
            world
                .call(
                    &item(world, &verification, &text("errors")).await?,
                    "append",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("database health probe: ");
                        shown_2 += &shown(world, &open_error, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?;
        }
        let conn = call(
            world,
            "sqlite3:connect",
            Args::new([call(world, "builtins:str", Args::new([output.clone()])).await?])
                .with("isolation_level", Val::None),
        )
        .await?;
        let mut done_3 = block(async {
            call(
                world,
                "persistence.sqlite.admin._recovery:_verify_structure",
                Args::new([conn.clone(), verification.clone()]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.admin._recovery:_verify_row_counts",
                Args::new([conn.clone(), verification.clone()])
                    .with("expected_counts", expected_counts.clone())
                    .with("copy_report", copy_report.clone())
                    .with("allow_partial", allow_partial.clone())
                    .with("orphan_cleanup", orphan_cleanup.clone()),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.admin._recovery:_verify_fts_indexes",
                Args::new([conn.clone(), verification.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &item(world, &verification, &text("errors")).await?,
                            "append",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("verification query failed: ");
                                shown_5 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_5)
                            }]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        block(async {
            world.call(&conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_3?;
        put_item(
            world,
            &verification,
            &text("healthy"),
            Val::Bool(
                !(world
                    .is_true(&item(world, &verification, &text("errors")).await?)
                    .await?),
            ),
        )
        .await?;
        put_item(
            world,
            &verification,
            &text("complete"),
            call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_7 = item(world, &verification, &text("healthy")).await?;
                    if world.is_true(&first_7).await? {
                        Val::Bool(
                            !(world
                                .is_true(&item(world, &verification, &text("loss_detected")).await?)
                                .await?),
                        )
                    } else {
                        first_7
                    }
                }]),
            )
            .await?,
        )
        .await?;
        Ok(verification.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_sanitize_session_model_config`
fn sanitize_session_model_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let destination = locals.take("destination");
        if !contains(
            world,
            &call(
                world,
                "persistence.sqlite.admin._recovery:_table_columns",
                Args::new([destination.clone(), text("sessions")]),
            )
            .await?,
            &text("model_config"),
        )
        .await?
        {
            return Ok(Val::Int(0));
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._recovery:_immediate_transaction",
            Args::new([destination.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.admin._recovery:_reconcile",
                    Args::new([
                        destination.clone(),
                        text("sessions"),
                        text("model_config IS NOT NULL AND json_valid(model_config) = 0"),
                        text("UPDATE sessions SET model_config = '{}'"),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_repair_out_of_window_timestamps`
fn repair_out_of_window_timestamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let destination = locals.take("destination");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "persistence.sqlite.admin._recovery:_table_columns",
                    Args::new([destination.clone(), text("messages")]),
                )
                .await?,
                call(
                    world,
                    "persistence.sqlite.admin._recovery:_table_columns",
                    Args::new([destination.clone(), text("sessions")]),
                )
                .await?,
            ]),
        )
        .await?;
        let message_columns = part_1;
        let session_columns = part_2;
        let ok_ = {
            let mut shown_3 = String::new();
            shown_3.push_str("BETWEEN ");
            shown_3 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.admin._recovery:EPOCH_MIN")
                    .await?,
                'r',
                "",
            )
            .await?;
            shown_3.push_str(" AND ");
            shown_3 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.admin._recovery:EPOCH_MAX")
                    .await?,
                'r',
                "",
            )
            .await?;
            Val::from(shown_3)
        };
        let now = text("CAST(strftime('%s', 'now') AS REAL)");
        let mut repaired = Val::Int(0);
        let scope_4 = call(
            world,
            "persistence.sqlite.admin._recovery:_immediate_transaction",
            Args::new([destination.clone()]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
if contains(world, &message_columns, &text("timestamp")).await? {
repaired = change(world, Op::Add, &repaired, &call(world, "persistence.sqlite.admin._recovery:_reconcile", Args::new([destination.clone(), text("messages"), { let mut shown_6 = String::new();
shown_6.push_str("NOT (timestamp ");
shown_6 += &shown(world, &ok_, ' ', "").await?;
shown_6.push_str(")");
Val::from(shown_6) }, { let mut shown_7 = String::new();
shown_7.push_str("UPDATE messages SET timestamp = COALESCE((SELECT p.timestamp FROM messages p WHERE p.session_id = messages.session_id AND p.id < messages.id AND p.timestamp ");
shown_7 += &shown(world, &ok_, ' ', "").await?;
shown_7.push_str(" ORDER BY p.id DESC LIMIT 1),(SELECT n.timestamp FROM messages n WHERE n.session_id = messages.session_id AND n.id > messages.id AND n.timestamp ");
shown_7 += &shown(world, &ok_, ' ', "").await?;
shown_7.push_str(" ORDER BY n.id LIMIT 1),(SELECT s.started_at FROM sessions s WHERE s.id = messages.session_id AND s.started_at ");
shown_7 += &shown(world, &ok_, ' ', "").await?;
shown_7.push_str("), ");
shown_7 += &shown(world, &now, ' ', "").await?;
shown_7.push_str(")");
Val::from(shown_7) }])).await?).await?;
}
if contains(world, &session_columns, &text("started_at")).await? {
repaired = change(world, Op::Add, &repaired, &call(world, "persistence.sqlite.admin._recovery:_reconcile", Args::new([destination.clone(), text("sessions"), { let mut shown_8 = String::new();
shown_8.push_str("NOT (started_at ");
shown_8 += &shown(world, &ok_, ' ', "").await?;
shown_8.push_str(")");
Val::from(shown_8) }, { let mut shown_9 = String::new();
shown_9.push_str("UPDATE sessions SET started_at = COALESCE((SELECT MIN(m.timestamp) FROM messages m WHERE m.session_id = sessions.id AND m.timestamp ");
shown_9 += &shown(world, &ok_, ' ', "").await?;
shown_9.push_str("), ");
shown_9 += &shown(world, &now, ' ', "").await?;
shown_9.push_str(")");
Val::from(shown_9) }])).await?).await?;
}
let mut each_10 = Each::of(world, &Val::tuple([text("ended_at"), text("last_activity_at")])).await?;
while let Some(thing_11) = each_10.next(world).await? {
let column = thing_11;
if contains(world, &session_columns, &column).await? {
repaired = change(world, Op::Add, &repaired, &call(world, "persistence.sqlite.admin._recovery:_reconcile", Args::new([destination.clone(), text("sessions"), { let mut shown_12 = String::new();
shown_12.push_str("NOT (");
shown_12 += &shown(world, &column, ' ', "").await?;
shown_12.push_str(" ");
shown_12 += &shown(world, &ok_, ' ', "").await?;
shown_12.push_str(")");
Val::from(shown_12) }, { let mut shown_13 = String::new();
shown_13.push_str("UPDATE sessions SET ");
shown_13 += &shown(world, &column, ' ', "").await?;
shown_13.push_str(" = NULL");
Val::from(shown_13) }])).await?).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_4, done_5).await?;
        Ok(repaired.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_finalize_derived_metadata`
fn finalize_derived_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let destination = locals.take("destination");
        let model_config_reset = call(
            world,
            "persistence.sqlite.admin._recovery:_sanitize_session_model_config",
            Args::new([destination.clone()]),
        )
        .await?;
        let timestamps_repaired = call(
            world,
            "persistence.sqlite.admin._recovery:_repair_out_of_window_timestamps",
            Args::new([destination.clone()]),
        )
        .await?;
        let fts_tables = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&world.call(&destination, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type='table' AND name IN ('messages_fts', 'messages_fts_trigram')")])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(call(world, "builtins:str", Args::new([item(world, &row, &Val::Int(0)).await?])).await?);
}
all_1 }).await?;
        let result = {
            let new_4 = NewDict::default();
            new_4.put(
                text("fts_tables"),
                call(world, "builtins:sorted", Args::new([fts_tables.clone()])).await?,
            );
            new_4.put(text("finalized"), Val::Bool(false));
            new_4.put(text("model_config_reset"), model_config_reset.clone());
            new_4.put(text("timestamps_repaired"), timestamps_repaired.clone());
            new_4.done()
        };
        if !equal(
            world,
            &fts_tables,
            &set(
                world,
                vec![text("messages_fts"), text("messages_fts_trigram")],
            )
            .await?,
        )
        .await?
        {
            put_item(
                world,
                &result,
                &text("error"),
                text("fresh destination is missing required FTS tables"),
            )
            .await?;
            return Ok(result.clone());
        }
        let fts_keys = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &world
                        .look_up("persistence.sqlite.admin._recovery:_GENERATED_META_KEYS")
                        .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let key = thing_7;
                    if !(world
                        .is_true(
                            &world
                                .call(&key, "startswith", Args::new([text("fts_")]))
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_5.push(key.clone());
                }
                all_5
            })]),
        )
        .await?;
        let placeholders = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &fts_keys).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let _unused = thing_10;
                        all_8.push(text("?"));
                    }
                    all_8
                })]),
            )
            .await?;
        let scope_11 = call(
            world,
            "persistence.sqlite.admin._recovery:_immediate_transaction",
            Args::new([destination.clone()]),
        )
        .await?;
        enter(world, &scope_11).await?;
        let done_12 = block(async {
world.call(&destination, "execute", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("DELETE FROM state_meta WHERE key IN (");
shown_13 += &shown(world, &placeholders, ' ', "").await?;
shown_13.push_str(")");
Val::from(shown_13) }, fts_keys.clone()])).await?;
world.call(&destination, "execute", Args::new([text("INSERT INTO state_meta(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([text("fts_storage_version"), call(world, "builtins:str", Args::new([world.look_up("persistence.sqlite.admin._recovery:FTS_STORAGE_VERSION").await?])).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_11, done_12).await?;
        put_item(world, &result, &text("finalized"), Val::Bool(true)).await?;
        Ok(result.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_lost_and_found_plausibility_errors`
fn lost_and_found_plausibility_errors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch_low = world
            .look_up("persistence.sqlite.admin._lost_and_found:_EPOCH_LOW")
            .await?;
        let stub_title_prefix = world
            .look_up("persistence.sqlite.admin._lost_and_found:STUB_TITLE_PREFIX")
            .await?;
        let errors = list(vec![]);
        let checks = Val::tuple([
            Val::tuple([text("sessions"), text("started_at"), {
                let mut shown_1 = String::new();
                shown_1.push_str("WHERE COALESCE(title, '') NOT LIKE '");
                shown_1 += &shown(world, &stub_title_prefix, ' ', "").await?;
                shown_1.push_str("%'");
                Val::from(shown_1)
            }]),
            Val::tuple([text("messages"), text("timestamp"), text("")]),
        ]);
        let mut each_2 = Each::of(world, &checks).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
            let table = part_4;
            let column = part_5;
            let mapped_filter = part_6;
            let [part_8] = unpack(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([{
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("SELECT COUNT(*) FROM ");
                                    shown_7 += &shown(world, &table, ' ', "").await?;
                                    shown_7.push_str(" ");
                                    shown_7 += &shown(world, &mapped_filter, ' ', "").await?;
                                    Val::from(shown_7)
                                }]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            let total = part_8;
            if !world.is_true(&total).await? {
                continue;
            }
            let [part_10] = unpack(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    {
                                        let mut shown_9 = String::new();
                                        shown_9.push_str("SELECT COUNT(*) FROM ");
                                        shown_9 += &shown(world, &table, ' ', "").await?;
                                        shown_9.push_str(" ");
                                        shown_9 += &shown(world, &mapped_filter, ' ', "").await?;
                                        shown_9.push_str(" ");
                                        shown_9 += &shown(
                                            world,
                                            &if world.is_true(&mapped_filter).await? {
                                                text("AND")
                                            } else {
                                                text("WHERE")
                                            },
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_9.push_str(" (");
                                        shown_9 += &shown(world, &column, ' ', "").await?;
                                        shown_9.push_str(" IS NULL OR ");
                                        shown_9 += &shown(world, &column, ' ', "").await?;
                                        shown_9.push_str(" < ?)");
                                        Val::from(shown_9)
                                    },
                                    Val::tuple([epoch_low.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            let implausible = part_10;
            if equal(world, &implausible, &total).await? {
                world.call(&errors, "append", Args::new([{ let mut shown_11 = String::new();
shown_11 += &shown(world, &table, ' ', "").await?;
shown_11.push_str(".");
shown_11 += &shown(world, &column, ' ', "").await?;
shown_11.push_str(" is implausible in all ");
shown_11 += &shown(world, &total, ' ', "").await?;
shown_11.push_str(" salvaged row(s) (NULL or before 2001-09): the source's physical column order did not match the destination template, so cells were mapped onto the wrong columns");
Val::from(shown_11) }])).await?;
            }
        }
        Ok(errors.clone())
    })
}

/// `persistence.sqlite.admin._recovery:_recover_via_lost_and_found`
fn recover_via_lost_and_found(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let snapshot_source = locals.take("snapshot_source");
        let snapshot_dir = locals.take("snapshot_dir");
        let output = locals.take("output");
        let inspection = locals.take("inspection");
        let disk_space = locals.take("disk_space");
        let missing_required = locals.take("missing_required");
        let sqlite3_cli_guidance = world
            .look_up("persistence.sqlite.admin._lost_and_found:SQLITE3_CLI_GUIDANCE")
            .await?;
        let lostandfounderror = world
            .look_up("persistence.sqlite.admin._lost_and_found:LostAndFoundError")
            .await?;
        let find_sqlite3_cli = world
            .look_up("persistence.sqlite.admin._lost_and_found:find_sqlite3_cli")
            .await?;
        let find_sqlite3_cli_refusal = world
            .look_up("persistence.sqlite.admin._lost_and_found:find_sqlite3_cli_refusal")
            .await?;
        let map_lost_and_found_rows = world
            .look_up("persistence.sqlite.admin._lost_and_found:map_lost_and_found_rows")
            .await?;
        let rebuild_fts_indexes = world
            .look_up("persistence.sqlite.admin._lost_and_found:rebuild_fts_indexes")
            .await?;
        let run_cli_lost_and_found_recover = world
            .look_up("persistence.sqlite.admin._lost_and_found:run_cli_lost_and_found_recover")
            .await?;
        let stub_missing_parent_sessions = world
            .look_up("persistence.sqlite.admin._lost_and_found:stub_missing_parent_sessions")
            .await?;
        let missing = world
            .call(&text(", "), "join", Args::new([missing_required.clone()]))
            .await?;
        let sqlite3_bin = world
            .call(&find_sqlite3_cli, "__call__", Args::default())
            .await?;
        if sqlite3_bin.is_none() {
            let refusal = world
                .call(&find_sqlite3_cli_refusal, "__call__", Args::default())
                .await?;
            if equal(
                world,
                &world
                    .call(&refusal, "get", Args::new([text("reason")]))
                    .await?,
                &text("wal_reset_vulnerable"),
            )
            .await?
            {
                return Err(raised(world, &call(world, "persistence.sqlite.admin._recovery:SessionRecoverySourceError", Args::new([op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &op(world, Op::Add, &text("Partial recovery requires a page-level salvage shell, but the only sqlite3 CLI on PATH is not safe to use for it: it "), &item(world, &refusal, &text("detail")).await?).await?, &text(". The readable table schemas for: ")).await?, &world.call(&text(", "), "join", Args::new([missing_required.clone()])).await?).await?, &text(" are still required.")).await?])).await?).await);
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._recovery:SessionRecoverySourceError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str(
                            "Partial recovery still requires readable table schemas for: ",
                        );
                        shown_1 += &shown(world, &missing, ' ', "").await?;
                        shown_1.push_str(". ");
                        shown_1 += &shown(world, &sqlite3_cli_guidance, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let lf_path = op(world, Op::Div, &snapshot_dir, &text("lost_and_found.db")).await?;
        let mut cli_report = Val::None;
        let mut done_2 = block(async {
            cli_report = world
                .call(
                    &run_cli_lost_and_found_recover,
                    "__call__",
                    Args::new([
                        snapshot_source.clone(),
                        lf_path.clone(),
                        sqlite3_bin.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([lostandfounderror.clone(), world.name("builtins:OSError")?]),
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._recovery:SessionRecoverySourceError",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str(
                                    "Partial recovery could not read the table schemas for: ",
                                );
                                shown_4 += &shown(world, &missing, ' ', "").await?;
                                shown_4.push_str(", and page-level .recover salvage failed: ");
                                shown_4 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_4)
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
        done_2?;
        let lf_conn = call(
            world,
            "sqlite3:connect",
            Args::new([call(world, "builtins:str", Args::new([lf_path.clone()])).await?])
                .with("isolation_level", Val::None),
        )
        .await?;
        let destination_conn = call(
            world,
            "persistence.sqlite.admin._recovery:_fresh_destination",
            Args::new([output.clone()]),
        )
        .await?;
        let mut mapping = Val::None;
        let mut stubbing = Val::None;
        let mut fts = Val::None;
        let mut derived_metadata = Val::None;
        let done_5 = block(async {
            mapping = world
                .call(
                    &map_lost_and_found_rows,
                    "__call__",
                    Args::new([lf_conn.clone(), destination_conn.clone()]),
                )
                .await?;
            stubbing = world
                .call(
                    &stub_missing_parent_sessions,
                    "__call__",
                    Args::new([destination_conn.clone()]),
                )
                .await?;
            fts = world
                .call(
                    &rebuild_fts_indexes,
                    "__call__",
                    Args::new([destination_conn.clone()]),
                )
                .await?;
            derived_metadata = call(
                world,
                "persistence.sqlite.admin._recovery:_finalize_derived_metadata",
                Args::new([destination_conn.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&lf_conn, "close", Args::default()).await?;
            world
                .call(&destination_conn, "close", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_5?;
        let copy_report = {
            let new_7 = NewDict::default();
            let mut each_8 = Each::of(
                world,
                &Val::tuple([
                    text("sessions"),
                    text("messages"),
                    text("session_model_usage"),
                ]),
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let table = thing_9;
                new_7.put(table.clone(), { let new_10 = NewDict::default();
new_10.put(text("mode"), text("lost_and_found_salvage"));
new_10.put(text("status"), text("partial"));
new_10.put(text("copied_rows"), op(world, Op::Add, &call(world, "builtins:int", Args::new([{ let first_11 = world.call(&item(world, &mapping, &text("direct_table_rows")).await?, "get", Args::new([table.clone()])).await?;
if world.is_true(&first_11).await? { first_11 } else { Val::Int(0) } }])).await?, &call(world, "builtins:int", Args::new([{ let first_12 = world.call(&item(world, &mapping, &text("mapped")).await?, "get", Args::new([table.clone()])).await?;
if world.is_true(&first_12).await? { first_12 } else { Val::Int(0) } }])).await?).await?);
new_10.put(text("error"), text("recovered via page-level lost_and_found salvage; row completeness cannot be verified against the source"));
new_10.done() });
            }
            new_7.done()
        };
        let orphan_cleanup = {
            let new_13 = NewDict::default();
            new_13.put(
                text("sessions_reconstructed"),
                item(world, &stubbing, &text("sessions_stubbed")).await?,
            );
            new_13.put(
                text("messages_retained"),
                item(world, &stubbing, &text("messages_retained")).await?,
            );
            new_13.put(text("messages_removed"), Val::Int(0));
            new_13.put(text("total_removed_or_relinked"), Val::Int(0));
            new_13.done()
        };
        let verification = call(
            world,
            "persistence.sqlite.admin._recovery:_verify_recovered_database",
            Args::new([output.clone()])
                .with("expected_counts", {
                    let new_14 = NewDict::default();
                    new_14.put(text("sessions"), Val::None);
                    new_14.put(text("messages"), Val::None);
                    new_14.done()
                })
                .with("copy_report", copy_report.clone())
                .with("allow_partial", Val::Bool(true))
                .with("orphan_cleanup", orphan_cleanup.clone()),
        )
        .await?;
        world.call(&item(world, &verification, &text("warnings")).await?, "append", Args::new([text("BEST-EFFORT page-level salvage: the source table schemas were unreadable, so rows were rebuilt from raw pages and mapped heuristically. Review every count before trusting this output.")])).await?;
        if world
            .is_true(
                &world
                    .call(&cli_report, "get", Args::new([text("header_zeroed")]))
                    .await?,
            )
            .await?
        {
            world.call(&item(world, &verification, &text("warnings")).await?, "append", Args::new([text("header salvage: SQLite refused the source outright (page-1 header damaged, 'file is not a database'); the header of the private snapshot copy was zeroed so .recover could walk the surviving pages. Rows written only to a -wal after the last checkpoint are not included.")])).await?;
        }
        world
            .call(
                &verification,
                "update",
                Args::default()
                    .with("loss_detected", Val::Bool(true))
                    .with("complete", Val::Bool(false)),
            )
            .await?;
        let plausibility_conn = call(
            world,
            "sqlite3:connect",
            Args::new([call(world, "builtins:str", Args::new([output.clone()])).await?])
                .with("isolation_level", Val::None),
        )
        .await?;
        let mut plausibility_errors = Val::None;
        let done_15 = block(async {
            plausibility_errors = call(
                world,
                "persistence.sqlite.admin._recovery:_lost_and_found_plausibility_errors",
                Args::new([plausibility_conn.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world
                .call(&plausibility_conn, "close", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_15?;
        let guessed = call(
            world,
            "builtins:int",
            Args::new([{
                let first_17 = world
                    .call(
                        &mapping,
                        "get",
                        Args::new([text("unrecognized_layout_rows")]),
                    )
                    .await?;
                if world.is_true(&first_17).await? {
                    first_17
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        if world.is_true(&guessed).await? {
            let widths = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_18 = Vec::new();
                        let mut each_19 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world
                                    .call(
                                        &{
                                            let first_21 = world
                                                .call(
                                                    &mapping,
                                                    "get",
                                                    Args::new([text("unrecognized_layout_widths")]),
                                                )
                                                .await?;
                                            if world.is_true(&first_21).await? {
                                                first_21
                                            } else {
                                                NewDict::default().done()
                                            }
                                        },
                                        "items",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_20) = each_19.next(world).await? {
                            let [part_22, part_23] = unpack(world, &thing_20).await?;
                            let kind = part_22;
                            let ws = part_23;
                            all_18.push({
                                let mut shown_24 = String::new();
                                shown_24 += &shown(world, &kind, ' ', "").await?;
                                shown_24.push_str(" rows with ");
                                shown_24 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &text("/"),
                                            "join",
                                            Args::new([call(
                                                world,
                                                "builtins:map",
                                                Args::new([
                                                    world.name("builtins:str")?,
                                                    call(
                                                        world,
                                                        "builtins:sorted",
                                                        Args::new([ws.clone()]),
                                                    )
                                                    .await?,
                                                ]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_24.push_str(" fields");
                                Val::from(shown_24)
                            });
                        }
                        all_18
                    })]),
                )
                .await?;
            world.call(&plausibility_errors, "append", Args::new([{ let mut shown_25 = String::new();
shown_25 += &shown(world, &guessed, ' ', "").await?;
shown_25.push_str(" salvaged row(s) matched no known physical column layout and were mapped positionally (");
shown_25 += &shown(world, &widths, ' ', "").await?;
shown_25.push_str("); their fields may be shifted. Inspect those sessions before trusting them.");
Val::from(shown_25) }])).await?;
        }
        if world.is_true(&plausibility_errors).await? {
            world
                .call(
                    &item(world, &verification, &text("errors")).await?,
                    "extend",
                    Args::new([plausibility_errors.clone()]),
                )
                .await?;
            put_item(world, &verification, &text("healthy"), Val::Bool(false)).await?;
        }
        call(
            world,
            "persistence.sqlite.admin._recovery:_recovery_report",
            Args::new([
                source.clone(),
                output.clone(),
                inspection.clone(),
                disk_space.clone(),
                verification.clone(),
            ])
            .with("on_source_change", text("healthy"))
            .with("allow_partial", Val::Bool(true))
            .with("mode", text("lost_and_found_salvage"))
            .with("best_effort", Val::Bool(true))
            .with("unreadable_schemas", missing_required.clone())
            .with("sqlite3_cli", cli_report.clone())
            .with("lost_and_found", mapping.clone())
            .with("session_stubs", stubbing.clone())
            .with("fts_rebuild", fts.clone())
            .with("copy", copy_report.clone())
            .with("orphan_cleanup", orphan_cleanup.clone())
            .with("derived_metadata", derived_metadata.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.admin._recovery:_recovery_report`
fn recovery_report(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let output = locals.take("output");
        let inspection = locals.take("inspection");
        let disk_space = locals.take("disk_space");
        let verification = locals.take("verification");
        let on_source_change = locals.take("on_source_change");
        let fields = locals.take("fields");
        let source_unchanged = Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._recovery:_source_fingerprint",
                    Args::new([source.clone()]),
                )
                .await?,
                &item(world, &inspection, &text("source_fingerprint")).await?,
            )
            .await?,
        );
        if !world.is_true(&source_unchanged).await? {
            world
                .call(
                    &item(world, &verification, &text("errors")).await?,
                    "append",
                    Args::new([text("the source database bundle changed during recovery")]),
                )
                .await?;
            put_item(world, &verification, &on_source_change, Val::Bool(false)).await?;
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("operation"), text("recover"));
            new_1.put(
                text("source"),
                call(world, "builtins:str", Args::new([source.clone()])).await?,
            );
            new_1.put(
                text("output"),
                call(world, "builtins:str", Args::new([output.clone()])).await?,
            );
            new_1.put(
                text("source_bundle"),
                item(world, &inspection, &text("source_bundle")).await?,
            );
            new_1.put(
                text("source_fingerprint"),
                item(world, &inspection, &text("source_fingerprint")).await?,
            );
            new_1.put(text("source_unchanged"), source_unchanged.clone());
            new_1.put(text("disk_space"), disk_space.clone());
            new_1.put(text("inspection"), {
                let new_2 = NewDict::default();
                new_2.put(
                    text("journal_mode"),
                    world
                        .call(&inspection, "get", Args::new([text("journal_mode")]))
                        .await?,
                );
                new_2.put(
                    text("tables"),
                    item(world, &inspection, &text("tables")).await?,
                );
                new_2.put(
                    text("errors"),
                    item(world, &inspection, &text("errors")).await?,
                );
                new_2.put(
                    text("warnings"),
                    item(world, &inspection, &text("warnings")).await?,
                );
                new_2.done()
            });
            new_1.all(&fields, world).await?;
            new_1.put(text("verification"), verification.clone());
            new_1.put(
                text("complete"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_3 = world
                            .call(&verification, "get", Args::new([text("complete")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            source_unchanged.clone()
                        } else {
                            first_3
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(
                text("partial"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&verification, "get", Args::new([text("loss_detected")]))
                        .await?]),
                )
                .await?,
            );
            new_1.put(
                text("verified"),
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_4 = world
                            .call(&verification, "get", Args::new([text("healthy")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            source_unchanged.clone()
                        } else {
                            first_4
                        }
                    }]),
                )
                .await?,
            );
            new_1.put(text("installed"), Val::Bool(false));
            new_1.put(text("runtime_state"), {
                let new_5 = NewDict::default();
                new_5.put(
                    text("policy"),
                    text("transcript-only; runtime ledger excluded; fresh epoch on activation"),
                );
                new_5.put(text("excluded_tables"), {
                    let new_6 = NewDict::default();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .look_up("persistence.sqlite.admin._recovery:_RUNTIME_TABLES")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let table = thing_8;
                        new_6.put(
                            table.clone(),
                            world
                                .call(
                                    &item(world, &inspection, &text("tables")).await?,
                                    "get",
                                    Args::new([table.clone(), NewDict::default().done()]),
                                )
                                .await?,
                        );
                    }
                    new_6.done()
                });
                new_5.done()
            });
            new_1.done()
        })
    })
}

/// `persistence.sqlite.admin._recovery:recover_session_database`
fn recover_session_database(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_path = locals.take("source_path");
        let output_path = locals.take("output_path");
        let work_dir = locals.take("work_dir");
        let chunk_size = locals.take("chunk_size");
        let progress_cb = locals.take("progress_cb");
        let allow_partial = locals.take("allow_partial");
        let ownershipconflict = world
            .look_up("gateway.runtime_ownership:OwnershipConflict")
            .await?;
        let exclusive_maintenance = world
            .look_up("gateway.runtime_ownership:exclusive_maintenance")
            .await?;
        let nullcontext = world.look_up("contextlib:nullcontext").await?;
        let mut _unused = Val::None;
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.admin._recovery:_validate_paths",
                Args::new([source_path.clone()])
                    .with("output_path", output_path.clone())
                    .with("work_dir", work_dir.clone()),
            )
            .await?,
        )
        .await?;
        _unused = part_1;
        let output = part_2;
        _unused = part_3;
        if !!output.is_none() {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let guard = if equal(world, &world.get(&output, "name").await?, &text("state.db")).await? {
            world
                .call(
                    &exclusive_maintenance,
                    "__call__",
                    Args::new([list(vec![world.get(&output, "parent").await?])]),
                )
                .await?
        } else {
            world
                .call(&nullcontext, "__call__", Args::default())
                .await?
        };
        let mut done_4 = block(async {
            let scope_5 = guard.clone();
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.admin._recovery:_recover_session_database_output",
                        Args::new([source_path.clone(), output_path.clone()])
                            .with("work_dir", work_dir.clone())
                            .with("chunk_size", chunk_size.clone())
                            .with("progress_cb", progress_cb.clone())
                            .with("allow_partial", allow_partial.clone()),
                    )
                    .await?,
                ));
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_4 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &ownershipconflict).await? {
                let exc = Val::from(error_7.clone());
                done_4 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin._recovery:SessionRecoverySafetyError",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?
                            ]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._recovery:_recover_session_database_output`
fn recover_session_database_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_path = locals.take("source_path");
        let output_path = locals.take("output_path");
        let work_dir = locals.take("work_dir");
        let chunk_size = locals.take("chunk_size");
        let progress_cb = locals.take("progress_cb");
        let allow_partial = locals.take("allow_partial");
        if ordered(world, &chunk_size, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._recovery:SessionRecoverySafetyError",
                    Args::new([text("chunk_size must be greater than zero")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.admin._recovery:_validate_paths",
                Args::new([source_path.clone()])
                    .with("output_path", output_path.clone())
                    .with("work_dir", work_dir.clone()),
            )
            .await?,
        )
        .await?;
        let source = part_1;
        let output = part_2;
        let work_root = part_3;
        if !!output.is_none() {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let disk_space = call(
            world,
            "persistence.sqlite.admin._recovery:_disk_space_preflight",
            Args::new([
                source.clone(),
                work_root.clone(),
                world.get(&output, "parent").await?,
            ]),
        )
        .await?;
        let [part_4, part_5, part_6] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.admin._recovery:_snapshot_and_inspect",
                Args::new([source.clone(), work_root.clone()]),
            )
            .await?,
        )
        .await?;
        let temp_dir = part_4;
        let snapshot_source = part_5;
        let inspection = part_6;
        let done_7 = block(async {
if !(world.is_true(&world.call(&inspection, "get", Args::new([text("recoverable")])).await?).await?) && !world.is_true(&allow_partial).await? {
let reasons = world.call(&text("; "), "join", Args::new([{ let first_8 = world.call(&inspection, "get", Args::new([text("errors")])).await?;
if world.is_true(&first_8).await? { first_8 } else { list(vec![text("unknown source error")]) } }])).await?;
return Err(raised(world, &call(world, "persistence.sqlite.admin._recovery:SessionRecoverySourceError", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("Required canonical tables are not readable: ");
shown_9 += &shown(world, &reasons, ' ', "").await?;
shown_9.push_str(". Re-run with --allow-partial to salvage every readable row into a new database (the source is never modified).");
Val::from(shown_9) }])).await?).await);
}
let missing_required = list({ let mut all_10 = Vec::new();
let mut each_11 = Each::of(world, &Val::tuple([text("sessions"), text("messages")])).await?;
while let Some(thing_12) = each_11.next(world).await? {
let t = thing_12;
if !(!(world.is_true(&world.call(&item(world, &item(world, &inspection, &text("tables")).await?, &t).await?, "get", Args::new([text("available")])).await?).await?)) { continue; }
all_10.push(t.clone());
}
all_10 });
if world.is_true(&allow_partial).await? && world.is_true(&missing_required).await? {
return Ok(Flow::Return(call(world, "persistence.sqlite.admin._recovery:_recover_via_lost_and_found", Args::default().with("source", source.clone()).with("snapshot_source", snapshot_source.clone()).with("snapshot_dir", call(world, "persistence.sqlite.admin._recovery:Path", Args::new([world.get(&temp_dir, "name").await?])).await?).with("output", output.clone()).with("inspection", inspection.clone()).with("disk_space", disk_space.clone()).with("missing_required", missing_required.clone())).await?));
}
let source_conn = call(world, "persistence.sqlite.admin._recovery:_connect", Args::new([snapshot_source.clone()])).await?;
world.call(&source_conn, "execute", Args::new([text("PRAGMA writable_schema=ON")])).await?;
let mut destination_conn = Val::None;
let mut copy_report = Val::None;
let mut orphan_cleanup = Val::None;
let mut derived_metadata = Val::None;
let done_13 = block(async {
destination_conn = call(world, "persistence.sqlite.admin._recovery:_fresh_destination", Args::new([output.clone()]).with("topic_tables", Val::Bool({ let mut found_14 = false;
let mut each_16 = Each::of(world, &world.look_up("persistence.sqlite.admin._recovery:_TOPIC_TABLES").await?).await?;
'search_15: while let Some(thing_17) = each_16.next(world).await? {
let table_2 = thing_17;
if world.is_true(&world.call(&item(world, &item(world, &inspection, &text("tables")).await?, &table_2).await?, "get", Args::new([text("available")])).await?).await? {
found_14 = true;
break 'search_15;
}
}
found_14 }))).await?;
copy_report = NewDict::default().done();
let mut each_18 = Each::of(world, &Val::tuple({ let mut all_20 = Vec::new();
all_20.extend(world.items(&world.look_up("persistence.sqlite.admin._recovery:_CANONICAL_TABLES").await?).await?);
all_20.push(text("state_meta"));
all_20.extend(world.items(&world.look_up("persistence.sqlite.admin._recovery:_TOPIC_TABLES").await?).await?);
all_20.extend(world.items(&world.look_up("persistence.sqlite.admin._recovery:_AUXILIARY_TABLES").await?).await?);
all_20 })).await?;
while let Some(thing_19) = each_18.next(world).await? {
let table = thing_19;
if (!contains(world, &world.look_up("persistence.sqlite.admin._recovery:_CANONICAL_TABLES").await?, &table).await?) && !(world.is_true(&world.call(&item(world, &item(world, &inspection, &text("tables")).await?, &table).await?, "get", Args::new([text("available")])).await?).await?) {
put_item(world, &copy_report, &table, { let new_21 = NewDict::default();
new_21.put(text("status"), text("missing"));
new_21.put(text("copied_rows"), Val::Int(0));
new_21.done() }).await?;
continue;
}
if contains(world, &world.look_up("persistence.sqlite.admin._recovery:_AUXILIARY_TABLES").await?, &table).await? {
world.call(&item(world, &world.look_up("persistence.sqlite.admin._recovery:_AUXILIARY_TABLE_SCHEMAS").await?, &table).await?, "__call__", Args::new([destination_conn.clone()])).await?;
}
put_item(world, &copy_report, &table, call(world, "persistence.sqlite.admin._recovery:_copy_table", Args::new([source_conn.clone(), destination_conn.clone(), table.clone()]).with("salvage", allow_partial.clone()).with("chunk_size", chunk_size.clone()).with("progress_cb", progress_cb.clone()).with("source_rows", world.call(&item(world, &item(world, &inspection, &text("tables")).await?, &table).await?, "get", Args::new([text("rows")])).await?)).await?).await?;
}
orphan_cleanup = if world.is_true(&allow_partial).await? { call(world, "persistence.sqlite.admin._recovery:_cleanup_partial_orphans", Args::new([destination_conn.clone()])).await? } else { Val::None };
derived_metadata = call(world, "persistence.sqlite.admin._recovery:_finalize_derived_metadata", Args::new([destination_conn.clone()])).await?;
Ok(Flow::Next)
}).await;
block(async {
world.call(&source_conn, "close", Args::default()).await?;
if !destination_conn.is_none() {
world.call(&destination_conn, "close", Args::default()).await?;
}
Ok(Flow::Next)
}).await?;
done_13?;
let expected_counts = { let new_23 = NewDict::default();
let mut each_24 = Each::of(world, &Val::tuple({ let mut all_26 = Vec::new();
all_26.extend(world.items(&world.look_up("persistence.sqlite.admin._recovery:_CANONICAL_TABLES").await?).await?);
all_26.extend(world.items(&world.look_up("persistence.sqlite.admin._recovery:_AUXILIARY_TABLES").await?).await?);
all_26 })).await?;
while let Some(thing_25) = each_24.next(world).await? {
let table_2 = thing_25;
if !((contains(world, &world.look_up("persistence.sqlite.admin._recovery:_CANONICAL_TABLES").await?, &table_2).await?) || world.is_true(&world.call(&world.call(&item(world, &inspection, &text("tables")).await?, "get", Args::new([table_2.clone(), NewDict::default().done()])).await?, "get", Args::new([text("available")])).await?).await?) { continue; }
new_23.put(table_2.clone(), world.call(&item(world, &item(world, &inspection, &text("tables")).await?, &table_2).await?, "get", Args::new([text("rows")])).await?);
}
new_23.done() };
let verification = call(world, "persistence.sqlite.admin._recovery:_verify_recovered_database", Args::new([output.clone()]).with("expected_counts", expected_counts.clone()).with("copy_report", copy_report.clone()).with("allow_partial", allow_partial.clone()).with("orphan_cleanup", orphan_cleanup.clone())).await?;
return Ok(Flow::Return(call(world, "persistence.sqlite.admin._recovery:_recovery_report", Args::new([source.clone(), output.clone(), inspection.clone(), disk_space.clone(), verification.clone()]).with("on_source_change", text("complete")).with("allow_partial", allow_partial.clone()).with("copy", copy_report.clone()).with("orphan_cleanup", orphan_cleanup.clone()).with("derived_metadata", derived_metadata.clone())).await?));
}).await;
        block(async {
            world.call(&temp_dir, "cleanup", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.admin._recovery:_sidecar_path",
        sidecar_path
    ),
    code!(
        "persistence.sqlite.admin._recovery:_resolved_output_path",
        resolved_output_path
    ),
    code!(
        "persistence.sqlite.admin._recovery:_validate_paths",
        validate_paths
    ),
    code!(
        "persistence.sqlite.admin._recovery:_source_fingerprint",
        source_fingerprint
    ),
    code!(
        "persistence.sqlite.admin._recovery:_format_bytes",
        format_bytes
    ),
    code!(
        "persistence.sqlite.admin._recovery:_same_filesystem",
        same_filesystem
    ),
    code!(
        "persistence.sqlite.admin._recovery:_disk_space_preflight",
        disk_space_preflight
    ),
    code!(
        "persistence.sqlite.admin._recovery:_copy_source_bundle",
        copy_source_bundle
    ),
    code!(
        "persistence.sqlite.admin._recovery:_table_columns",
        table_columns
    ),
    code!("persistence.sqlite.admin._recovery:_count_rows", count_rows),
    code!("persistence.sqlite.admin._recovery:_connect", connect),
    code!(
        "persistence.sqlite.admin._recovery:_immediate_transaction",
        immediate_transaction
    ),
    code!(
        "persistence.sqlite.admin._recovery:_compatible_columns",
        compatible_columns
    ),
    code!(
        "persistence.sqlite.admin._recovery:_quoted_columns",
        quoted_columns
    ),
    code!("persistence.sqlite.admin._recovery:_copy_rows", copy_rows),
    code!(
        "persistence.sqlite.admin._recovery:_table_inventory",
        table_inventory
    ),
    code!(
        "persistence.sqlite.admin._recovery:_journal_mode",
        journal_mode
    ),
    code!(
        "persistence.sqlite.admin._recovery:_inspect_connection",
        inspect_connection
    ),
    code!(
        "persistence.sqlite.admin._recovery:_snapshot_and_inspect",
        snapshot_and_inspect
    ),
    code!(
        "persistence.sqlite.admin._recovery:inspect_session_database",
        inspect_session_database
    ),
    code!(
        "persistence.sqlite.admin._recovery:_fresh_destination",
        fresh_destination
    ),
    code!("persistence.sqlite.admin._recovery:_copy_table", copy_table),
    code!(
        "persistence.sqlite.admin._recovery:_append_skipped_range",
        append_skipped_range
    ),
    code!(
        "persistence.sqlite.admin._recovery:_salvage_rowid_bounds",
        salvage_rowid_bounds
    ),
    code!(
        "persistence.sqlite.admin._recovery:_probe_populated_edge",
        probe_populated_edge
    ),
    code!(
        "persistence.sqlite.admin._recovery:_RowidRangeSalvage.__init__",
        rowid_range_salvage_init
    ),
    code!(
        "persistence.sqlite.admin._recovery:_RowidRangeSalvage._keep",
        rowid_range_salvage_keep
    ),
    code!(
        "persistence.sqlite.admin._recovery:_RowidRangeSalvage._skip",
        rowid_range_salvage_skip
    ),
    code!(
        "persistence.sqlite.admin._recovery:_RowidRangeSalvage.recover_exact_rowid",
        rowid_range_salvage_recover_exact_rowid
    ),
    code!(
        "persistence.sqlite.admin._recovery:_RowidRangeSalvage.copy_range",
        rowid_range_salvage_copy_range
    ),
    code!(
        "persistence.sqlite.admin._recovery:_copy_table_salvage",
        copy_table_salvage
    ),
    code!(
        "persistence.sqlite.admin._recovery:_state_meta_result",
        state_meta_result
    ),
    code!(
        "persistence.sqlite.admin._recovery:_state_meta_precheck",
        state_meta_precheck
    ),
    code!(
        "persistence.sqlite.admin._recovery:_copy_state_meta",
        copy_state_meta
    ),
    code!(
        "persistence.sqlite.admin._recovery:_copy_state_meta.<locals>.keep_user_meta",
        copy_state_meta_keep_user_meta
    ),
    code!(
        "persistence.sqlite.admin._recovery:_placeholder_titles",
        placeholder_titles
    ),
    code!(
        "persistence.sqlite.admin._recovery:_reconstruct_missing_sessions",
        reconstruct_missing_sessions
    ),
    code!("persistence.sqlite.admin._recovery:_reconcile", reconcile),
    code!(
        "persistence.sqlite.admin._recovery:_cleanup_partial_orphans",
        cleanup_partial_orphans
    ),
    code!(
        "persistence.sqlite.admin._recovery:_verify_structure",
        verify_structure
    ),
    code!(
        "persistence.sqlite.admin._recovery:_verify_fts_indexes",
        verify_fts_indexes
    ),
    code!(
        "persistence.sqlite.admin._recovery:_verify_row_counts",
        verify_row_counts
    ),
    code!(
        "persistence.sqlite.admin._recovery:_verify_row_counts.<locals>.flag",
        verify_row_counts_flag
    ),
    code!(
        "persistence.sqlite.admin._recovery:_verify_recovered_database",
        verify_recovered_database
    ),
    code!(
        "persistence.sqlite.admin._recovery:_sanitize_session_model_config",
        sanitize_session_model_config
    ),
    code!(
        "persistence.sqlite.admin._recovery:_repair_out_of_window_timestamps",
        repair_out_of_window_timestamps
    ),
    code!(
        "persistence.sqlite.admin._recovery:_finalize_derived_metadata",
        finalize_derived_metadata
    ),
    code!(
        "persistence.sqlite.admin._recovery:_lost_and_found_plausibility_errors",
        lost_and_found_plausibility_errors
    ),
    code!(
        "persistence.sqlite.admin._recovery:_recover_via_lost_and_found",
        recover_via_lost_and_found
    ),
    code!(
        "persistence.sqlite.admin._recovery:_recovery_report",
        recovery_report
    ),
    code!(
        "persistence.sqlite.admin._recovery:recover_session_database",
        recover_session_database
    ),
    code!(
        "persistence.sqlite.admin._recovery:_recover_session_database_output",
        recover_session_database_output
    ),
];
