//! `hermes_cli.observability.shared_metrics.tasks` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics.tasks:ledger_dir`
fn ledger_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics.tasks:Path",
                        Args::new([home.clone()]),
                    )
                    .await?,
                    &text("telemetry"),
                )
                .await?,
                &text("shared_metrics"),
            )
            .await?,
            &world
                .look_up("hermes_cli.observability.shared_metrics.tasks:LEDGER_DIRNAME")
                .await?,
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics.tasks:purge_task_ledgers`
fn purge_task_ledgers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let shutil = world.look_up("shutil").await?;
        world
            .call(
                &shutil,
                "rmtree",
                Args::new([call(
                    world,
                    "hermes_cli.observability.shared_metrics.tasks:ledger_dir",
                    Args::new([home.clone()]),
                )
                .await?])
                .with("ignore_errors", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.tasks:interrupted_counts`
fn interrupted_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let execution_surfaces = world
            .look_up("hermes_cli.observability.shared_metrics_contract:EXECUTION_SURFACES")
            .await?;
        let task_entrypoints = world
            .look_up("hermes_cli.observability.shared_metrics_contract:TASK_ENTRYPOINTS")
            .await?;
        let totals = call(
            world,
            "hermes_cli.observability.shared_metrics.tasks:Counter",
            Args::default(),
        )
        .await?;
        let opened = if world
            .is_instance(&record, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&record, "get", Args::new([text("open")]))
                .await?
        } else {
            Val::None
        };
        let mut dims = Val::None;
        let mut each_1 = Each::of(
            world,
            &if world
                .is_instance(&opened, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&opened, "items", Args::default()).await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let count = part_4;
            let [part_5, part_6, part_7] = unpack(
                world,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([key.clone()])).await?,
                        "partition",
                        Args::new([text("|")]),
                    )
                    .await?,
            )
            .await?;
            let surface = part_5;
            let _unused = part_6;
            let entrypoint = part_7;
            let n = if world
                .is_instance(&count, &world.name("builtins:int")?)
                .await?
                && !(world
                    .is_instance(&count, &world.name("builtins:bool")?)
                    .await?)
            {
                count.clone()
            } else {
                Val::Int(0)
            };
            if ordered(world, &n, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                dims = Val::tuple([
                    if contains(world, &execution_surfaces, &surface).await? {
                        surface.clone()
                    } else {
                        text("unknown")
                    },
                    if contains(world, &task_entrypoints, &entrypoint).await? {
                        entrypoint.clone()
                    } else {
                        text("unknown")
                    },
                ]);
                put_item(world, &totals, &dims, call(world, "builtins:min", Args::new([world.look_up("hermes_cli.observability.shared_metrics.tasks:MAX_OPEN_PER_KEY").await?, op(world, Op::Add, &item(world, &totals, &dims).await?, &n).await?])).await?).await?;
            }
        }
        Ok(list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.call(&totals, "items", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let [part_13, part_14] = unpack(world, &part_11).await?;
                let surface_2 = part_13;
                let entrypoint_2 = part_14;
                let n_2 = part_12;
                all_8.push(Val::tuple([
                    {
                        let new_15 = NewDict::default();
                        new_15.put(text("entrypoint"), entrypoint_2.clone());
                        new_15.put(text("event"), text("interrupted"));
                        new_15.put(text("execution_surface"), surface_2.clone());
                        new_15.done()
                    },
                    n_2.clone(),
                ]));
            }
            all_8
        }))
    })
}

/// `hermes_cli.observability.shared_metrics.tasks:ledger_identity`
fn ledger_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let record = locals.take("record");
        let base = item(
            world,
            &world
                .call(&name, "split", Args::new([text(".json")]))
                .await?,
            &Val::Int(0),
        )
        .await?;
        let payload = call(
            world,
            "json:dumps",
            Args::new([
                if world
                    .is_instance(&record, &world.name("builtins:dict")?)
                    .await?
                {
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("name"), base.clone());
                        new_1.put(
                            text("start_time"),
                            world
                                .call(&record, "get", Args::new([text("start_time")]))
                                .await?,
                        );
                        new_1.put(
                            text("open"),
                            world
                                .call(&record, "get", Args::new([text("open")]))
                                .await?,
                        );
                        new_1.done()
                    }
                } else {
                    {
                        let new_2 = NewDict::default();
                        new_2.put(text("name"), base.clone());
                        new_2.done()
                    }
                },
            ])
            .with("sort_keys", Val::Bool(true))
            .with("default", world.name("builtins:str")?),
        )
        .await?;
        item(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world
                            .call(&payload, "encode", Args::new([text("utf-8")]))
                            .await?]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
            &slice(world, Val::None, Val::Int(32), Val::None).await?,
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics.tasks:_scan_window`
fn scan_window(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let own = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &call(world, "os:getpid", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(".json");
            Val::from(shown_1)
        };
        let names = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world.call(&directory, "iterdir", Args::default()).await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if !(!(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&p, "name").await?,
                                    "startswith",
                                    Args::new([text(".")]),
                                )
                                .await?,
                        )
                        .await?)
                        && (contains(world, &world.get(&p, "name").await?, &text(".json")).await?)
                        && (!equal(world, &world.get(&p, "name").await?, &own).await?))
                    {
                        continue;
                    }
                    all_2.push(p.clone());
                }
                all_2
            })]),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([names.clone()])).await?,
            &world
                .look_up(
                    "hermes_cli.observability.shared_metrics.tasks:MAX_FILES_INSPECTED_PER_START",
                )
                .await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(names.clone());
        }
        let cursor = op(world, Op::Div, &directory, &text(".scan-offset")).await?;
        let mut start = Val::None;
        let mut done_5 = block(async {
            start = op(
                world,
                Op::Mod,
                &call(
                    world,
                    "builtins:int",
                    Args::new([world
                        .call(
                            &cursor,
                            "read_text",
                            Args::default().with("encoding", text("ascii")),
                        )
                        .await?]),
                )
                .await?,
                &call(world, "builtins:len", Args::new([names.clone()])).await?,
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
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_5 = block(async {
                    start = Val::Int(0);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let window = item(world, &op(world, Op::Add, &item(world, &names, &slice(world, start.clone(), Val::None, Val::None).await?).await?, &item(world, &names, &slice(world, Val::None, start.clone(), Val::None).await?).await?).await?, &slice(world, Val::None, world.look_up("hermes_cli.observability.shared_metrics.tasks:MAX_FILES_INSPECTED_PER_START").await?, Val::None).await?).await?;
        let mut done_7 = block(async {
            world
                .call(
                    &cursor,
                    "write_text",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([op(
                            world,
                            Op::Add,
                            &start,
                            &call(world, "builtins:len", Args::new([window.clone()])).await?,
                        )
                        .await?]),
                    )
                    .await?])
                    .with("encoding", text("ascii")),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                done_7 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics.tasks:logger")
                                .await?,
                            "debug",
                            Args::new([text("Could not advance task ledger scan")])
                                .with("exc_info", error_8.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(window.clone())
    })
}

/// `hermes_cli.observability.shared_metrics.tasks:report_dead_task_ledgers`
fn report_dead_task_ledgers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let record_task_reconciliation_saved = world
            .look_up(
                "hermes_cli.observability.relay_shared_metrics:record_task_reconciliation_saved",
            )
            .await?;
        let claim = world
            .look_up("hermes_cli.observability.shared_metrics_process:_claim")
            .await?;
        let settle_claim = world
            .look_up("hermes_cli.observability.shared_metrics_process:settle_claim")
            .await?;
        let mut done_1 = block(async {
            let scope_2 = world
                .look_up("hermes_cli.observability.shared_metrics.tasks:_PASS_LOCK")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                call(
                    world,
                    "hermes_cli.observability.shared_metrics.tasks:_report_pass",
                    Args::new([
                        home.clone(),
                        record_task_reconciliation_saved.clone(),
                        claim.clone(),
                        settle_claim.clone(),
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics.tasks:logger")
                                .await?,
                            "debug",
                            Args::new([text("Dead task ledgers not reported")])
                                .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.tasks:_report_pass`
fn report_pass(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let record_saved = locals.take("record_saved");
        let claim = locals.take("claim");
        let settle = locals.take("settle");
        let directory = call(
            world,
            "hermes_cli.observability.shared_metrics.tasks:ledger_dir",
            Args::new([home.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&directory, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut applied = Val::Int(0);
        let mut claimed = Val::None;
        let mut record = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.observability.shared_metrics.tasks:_scan_window",
                Args::new([directory.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            if ordered(
                world,
                &applied,
                &world
                    .look_up("hermes_cli.observability.shared_metrics.tasks:MAX_LEDGERS_PER_START")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                break;
            }
            let mut done_3 = block(async {
                claimed = world
                    .call(&claim, "__call__", Args::new([path.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.observability.shared_metrics.tasks:logger")
                                    .await?,
                                "debug",
                                Args::new([text("Task ledger owner not checked")])
                                    .with("exc_info", error_4.clone()),
                            )
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if claimed.is_none() {
                continue;
            }
            applied = change(world, Op::Add, &applied, &Val::Int(1)).await?;
            let mut done_5 = block(async {
                record = call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &claimed,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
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
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_5 = block(async {
                        record = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let original = if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&path, "name").await?,
                            "endswith",
                            Args::new([text(".reporting")]),
                        )
                        .await?,
                )
                .await?)
            {
                path.clone()
            } else {
                world
                    .call(
                        &path,
                        "with_name",
                        Args::new([op(
                            world,
                            Op::Add,
                            &item(
                                world,
                                &world
                                    .call(
                                        &world.get(&path, "name").await?,
                                        "split",
                                        Args::new([text(".json")]),
                                    )
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                            &text(".json"),
                        )
                        .await?]),
                    )
                    .await?
            };
            let saved = world
                .call(
                    &record_saved,
                    "__call__",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics.tasks:ledger_identity",
                            Args::new([world.get(&original, "name").await?, record.clone()]),
                        )
                        .await?,
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics.tasks:interrupted_counts",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &settle,
                    "__call__",
                    Args::new([claimed.clone(), original.clone(), saved.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics.tasks:report_dead_task_ledgers_once`
fn report_dead_task_ledgers_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut done_1 = block(async {
            let key = call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "hermes_cli.observability.shared_metrics.tasks:Path",
                    Args::new([home.clone()]),
                )
                .await?]),
            )
            .await?;
            let scope_2 = world
                .look_up("hermes_cli.observability.shared_metrics.tasks:_SCANNED_LOCK")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                if contains(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics.tasks:_SCANNED_HOMES")
                        .await?,
                    &key,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::None));
                }
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics.tasks:_SCANNED_HOMES")
                            .await?,
                        "add",
                        Args::new([key.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let bind_profile_scope = world
                .look_up("agent.runtime_scope:bind_profile_scope")
                .await?;
            let scope_4 = world
                .call(
                    &bind_profile_scope,
                    "__call__",
                    Args::new([home.clone()]).with("hydrate_secrets", Val::Bool(false)),
                )
                .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                call(
                    world,
                    "hermes_cli.observability.shared_metrics.tasks:report_dead_task_ledgers",
                    Args::new([call(
                        world,
                        "hermes_cli.observability.shared_metrics.tasks:Path",
                        Args::new([home.clone()]),
                    )
                    .await?]),
                )
                .await?;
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
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics.tasks:logger")
                                .await?,
                            "debug",
                            Args::new([text("Dead task ledgers not scanned")])
                                .with("exc_info", error_6.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics.tasks:ledger_dir",
        ledger_dir
    ),
    code!(
        "hermes_cli.observability.shared_metrics.tasks:purge_task_ledgers",
        purge_task_ledgers
    ),
    code!(
        "hermes_cli.observability.shared_metrics.tasks:interrupted_counts",
        interrupted_counts
    ),
    code!(
        "hermes_cli.observability.shared_metrics.tasks:ledger_identity",
        ledger_identity
    ),
    code!(
        "hermes_cli.observability.shared_metrics.tasks:_scan_window",
        scan_window
    ),
    code!(
        "hermes_cli.observability.shared_metrics.tasks:report_dead_task_ledgers",
        report_dead_task_ledgers
    ),
    code!(
        "hermes_cli.observability.shared_metrics.tasks:_report_pass",
        report_pass
    ),
    code!(
        "hermes_cli.observability.shared_metrics.tasks:report_dead_task_ledgers_once",
        report_dead_task_ledgers_once
    ),
];
