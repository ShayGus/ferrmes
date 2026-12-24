//! `persistence.sqlite.admin._maintenance` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.admin._maintenance:_optimize_fts`
fn optimize_fts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        world
            .call(&holder, "_raise_if_db_corrupt", Args::default())
            .await?;
        let mut optimized = Val::Int(0);
        let scope_1 = world.get(&holder, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&holder, "_raise_if_db_replaced", Args::default())
                .await?;
            let conn = if !world.get(&holder, "_conn").await?.is_none() {
                world.get(&holder, "_conn").await?
            } else {
                world
                    .call(
                        &holder,
                        "_reopen_after_close_locked",
                        Args::default().with("context", text("write")),
                    )
                    .await?
            };
            let mut exc = Val::None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._maintenance:_present_fts_tables",
                    Args::new([holder.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let tbl = thing_4;
                let mut done_5 = block(async {
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_6 = String::new();
                                shown_6.push_str("INSERT INTO ");
                                shown_6 += &shown(world, &tbl, ' ', "").await?;
                                shown_6.push_str("(");
                                shown_6 += &shown(world, &tbl, ' ', "").await?;
                                shown_6.push_str(") VALUES('optimize')");
                                Val::from(shown_6)
                            }]),
                        )
                        .await?;
                    optimized = change(world, Op::Add, &optimized, &Val::Int(1)).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_5 {
                    let error_7 = error_7.clone();
                    if takes(
                        world,
                        &error_7,
                        &world.look_up("sqlite3:DatabaseError").await?,
                    )
                    .await?
                    {
                        exc = Val::from(error_7.clone());
                        done_5 = block(async {
                            world
                                .call(
                                    &world
                                        .look_up("persistence.sqlite.admin._maintenance:logger")
                                        .await?,
                                    "warning",
                                    Args::new([
                                        text("FTS optimize failed for %s: %s"),
                                        tbl.clone(),
                                        exc.clone(),
                                    ]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                done_5?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(optimized.clone())
    })
}

/// `persistence.sqlite.admin._maintenance:_try_checkpoint`
fn try_checkpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mode = locals.take("mode");
        let fail_msg = locals.take("fail_msg");
        let conn = world.get(&holder, "_conn").await?;
        if conn.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("PRAGMA wal_checkpoint(");
                        shown_2 += &shown(world, &mode, ' ', "").await?;
                        shown_2.push_str(")");
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._maintenance:logger")
                                .await?,
                            "debug",
                            Args::new([fail_msg.clone(), exc.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_TeardownProgress.info`
fn teardown_progress_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&this, "drained").await?,
                world.get(&this, "total").await?,
            ]),
        )
        .await?;
        let done = part_1;
        let total = part_2;
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("phase"), text("teardown"));
            new_3.put(
                text("percent"),
                if world.is_true(&total).await? {
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            Val::Int(100),
                            op(
                                world,
                                Op::Floor,
                                &op(world, Op::Mul, &Val::Int(100), &done).await?,
                                &total,
                            )
                            .await?,
                        ]),
                    )
                    .await?
                } else {
                    Val::Int(100)
                },
            );
            new_3.put(text("indexed"), done.clone());
            new_3.put(text("total"), total.clone());
            new_3.put(text("table"), world.get(&this, "table").await?);
            new_3.put(text("table_index"), world.get(&this, "table_index").await?);
            new_3.put(text("table_count"), world.get(&this, "table_count").await?);
            new_3.done()
        })
    })
}

/// `persistence.sqlite.admin._maintenance:_VacuumProgress.info`
fn vacuum_progress_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("phase"), text("vacuum"));
            new_1.put(text("percent"), Val::Int(0));
            new_1.put(text("indexed"), Val::Int(0));
            new_1.put(text("total"), Val::Int(0));
            new_1.put(
                text("elapsed"),
                op(
                    world,
                    Op::Sub,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &world.get(&this, "started").await?,
                )
                .await?,
            );
            new_1.put(text("size_bytes"), world.get(&this, "size_bytes").await?);
            new_1.put(
                text("estimated_bytes"),
                world.get(&this, "estimated_bytes").await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.admin._maintenance:_HolderWatch.__init__`
fn holder_watch_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scan = locals.take("scan");
        let interval = locals.take("interval");
        let [part_1, part_2] = unpack(world, &Val::tuple([scan.clone(), interval.clone()])).await?;
        world.set(&this, "_scan", part_1).await?;
        world.set(&this, "_interval", part_2).await?;
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                call(world, "threading:Event", Args::default()).await?,
                call(world, "threading:Event", Args::default()).await?,
            ]),
        )
        .await?;
        world.set(&this, "_held", part_3).await?;
        world.set(&this, "_stop", part_4).await?;
        world.set(&this, "_thread", Val::None).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_HolderWatch.held`
fn holder_watch_held(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&world.get(&this, "_held").await?, "is_set", Args::default())
            .await
    })
}

/// `persistence.sqlite.admin._maintenance:_HolderWatch._refresh`
fn holder_watch_refresh(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &if world
                    .is_true(&world.call(&this, "_scan", Args::default()).await?)
                    .await?
                {
                    world.get(&this, "_held.set").await?
                } else {
                    world.get(&this, "_held.clear").await?
                },
                "__call__",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_HolderWatch._run`
fn holder_watch_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        while !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "_stop").await?,
                        "wait",
                        Args::new([world.get(&this, "_interval").await?]),
                    )
                    .await?,
            )
            .await?)
        {
            world.call(&this, "_refresh", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_HolderWatch.__enter__`
fn holder_watch_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "_refresh", Args::default()).await?;
        world
            .set(
                &this,
                "_thread",
                call(
                    world,
                    "threading:Thread",
                    Args::default()
                        .with(
                            "target",
                            world
                                .get(
                                    &call(world, "contextvars:copy_context", Args::default())
                                        .await?,
                                    "run",
                                )
                                .await?,
                        )
                        .with("args", Val::tuple([world.get(&this, "_run").await?]))
                        .with("name", text("optimize-holder-watch"))
                        .with("daemon", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
        world
            .call(
                &world.get(&this, "_thread").await?,
                "start",
                Args::default(),
            )
            .await?;
        Ok(this.clone())
    })
}

/// `persistence.sqlite.admin._maintenance:_HolderWatch.__exit__`
fn holder_watch_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&world.get(&this, "_stop").await?, "set", Args::default())
            .await?;
        if !world.get(&this, "_thread").await?.is_none() {
            world
                .call(&world.get(&this, "_thread").await?, "join", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.__init__`
fn fts_storage_optimizer_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = locals.take("holder");
        world.set(&this, "_holder", holder.clone()).await?;
        world
            .set(
                &this,
                "_fts_chunk_rows",
                world.get(&this, "_FTS_REBUILD_CHUNK_ROWS").await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._next_chunk_rows`
fn fts_storage_optimizer_next_chunk_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut rows = locals.take("rows");
        let cost_s = locals.take("cost_s");
        let target_s = locals.take("target_s");
        let scale = op(
            world,
            Op::Div,
            &target_s,
            &call(
                world,
                "builtins:max",
                Args::new([cost_s.clone(), Val::Float(0.0001)]),
            )
            .await?,
        )
        .await?;
        rows = call(
            world,
            "builtins:int",
            Args::new([op(
                world,
                Op::Mul,
                &rows,
                &call(
                    world,
                    "builtins:min",
                    Args::new([
                        Val::Float(2.0),
                        call(
                            world,
                            "builtins:max",
                            Args::new([Val::Float(0.5), scale.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:min",
            Args::new([
                world.get(&this, "_FTS_REBUILD_CHUNK_MAX_ROWS").await?,
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        world.get(&this, "_FTS_REBUILD_CHUNK_MIN_ROWS").await?,
                        rows.clone(),
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_rebuild_finish`
fn fts_storage_optimizer_fts_rebuild_finish(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let do_ = world.closure("persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_rebuild_finish.<locals>._do", &[], fts_storage_optimizer_fts_rebuild_finish_do, vec![Param { name: "conn", kind: "", default: None }], &[("self", &this)]);
        world
            .call(
                &world.get(&this.get(), "_holder").await?,
                "_execute_write",
                Args::new([do_.clone()]),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("persistence.sqlite.admin._maintenance:logger")
                    .await?,
                "info",
                Args::new([text(
                    "Deferred FTS rebuild complete — all messages indexed.",
                )]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_rebuild_finish.<locals>._do`
fn fts_storage_optimizer_fts_rebuild_finish_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let this = locals.shared("self");
        let hw_row = call(
            world,
            "persistence.sqlite.admin._maintenance:_meta_row",
            Args::new([conn.clone(), text("fts_rebuild_high_water")]),
        )
        .await?;
        if !hw_row.is_none() {
            let hw = call(
                world,
                "builtins:int",
                Args::new([item(world, &hw_row, &Val::Int(0)).await?]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.admin._maintenance:_BASE_BOUNDARY_SWEEP_SQL").await?, Val::tuple([world.look_up("persistence.sqlite.admin._maintenance:FTS_TOOL_CONTENT_PREFIX_CHARS").await?, op(world, Op::Sub, &hw, &Val::Int(1000)).await?, op(world, Op::Add, &hw, &Val::Int(1000)).await?])])).await?;
            if world
                .is_true(&world.get(&this.get(), "_holder._trigram_available").await?)
                .await?
            {
                world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.admin._maintenance:_TRIGRAM_BOUNDARY_SWEEP_SQL").await?, Val::tuple([op(world, Op::Sub, &hw, &Val::Int(1000)).await?, op(world, Op::Add, &hw, &Val::Int(1000)).await?])])).await?;
            }
        }
        call(
            world,
            "persistence.sqlite.admin._maintenance:_delete_meta",
            Args::new([
                conn.clone(),
                text("fts_rebuild_high_water"),
                text("fts_rebuild_progress"),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.fts_rebuild_step`
fn fts_storage_optimizer_fts_rebuild_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let progress = locals.shared("progress");
        if !(world
            .is_true(&world.get(&this, "_holder._fts_enabled").await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let inserts = Shared::of(list(vec![
            world
                .look_up("persistence.sqlite.admin._maintenance:_CHUNK_INSERT_SQL")
                .await?,
        ]));
        if world
            .is_true(&world.get(&this, "_holder._trigram_available").await?)
            .await?
        {
            world
                .call(
                    &inserts.get(),
                    "append",
                    Args::new([world
                        .look_up("persistence.sqlite.admin._maintenance:_TRIGRAM_CHUNK_INSERT_SQL")
                        .await?]),
                )
                .await?;
        }
        let high_water_raw = world
            .call(
                &world.get(&this, "_holder").await?,
                "get_meta",
                Args::new([text("fts_rebuild_high_water")]),
            )
            .await?;
        if high_water_raw.is_none() {
            return Ok(Val::Bool(false));
        }
        let high_water =
            Shared::of(call(world, "builtins:int", Args::new([high_water_raw.clone()])).await?);
        let chunk = Shared::of(world.get(&this, "_fts_chunk_rows").await?);
        let do_ = world.closure("persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.fts_rebuild_step.<locals>._do", &[], fts_storage_optimizer_fts_rebuild_step_do, vec![Param { name: "conn", kind: "", default: None }], &[("chunk", &chunk), ("high_water", &high_water), ("inserts", &inserts), ("progress", &progress)]);
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world.get(&this, "_holder").await?,
                    "_execute_write",
                    Args::new([do_.clone()]),
                )
                .await?,
        )
        .await?;
        let more = part_1;
        let covered = part_2;
        if !progress.get().is_none() {
            let own_3 = progress.get();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_3, "indexed").await?,
                &covered,
            )
            .await?;
            world.set(&own_3, "indexed", new).await?;
        }
        if matches!(more.clone(), Val::Bool(false)) {
            let status = call(
                world,
                "persistence.sqlite.admin._maintenance:fts_rebuild_status",
                Args::new([world.get(&this, "_holder").await?]),
            )
            .await?;
            if (ordered(
                world,
                &high_water.get(),
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?)
                || (!status.is_none()
                    && (ordered(
                        world,
                        &item(world, &status, &text("indexed")).await?,
                        &item(world, &status, &text("total")).await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?))
            {
                world
                    .call(&this, "_fts_rebuild_finish", Args::default())
                    .await?;
            }
            return Ok(Val::Bool(false));
        }
        call(world, "builtins:bool", Args::new([more.clone()])).await
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.fts_rebuild_step.<locals>._do`
fn fts_storage_optimizer_fts_rebuild_step_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let chunk = locals.shared("chunk");
        let high_water = locals.shared("high_water");
        let inserts = locals.shared("inserts");
        let progress = locals.shared("progress");
        let row = call(
            world,
            "persistence.sqlite.admin._maintenance:_meta_row",
            Args::new([conn.clone(), text("fts_rebuild_progress")]),
        )
        .await?;
        if row.is_none() {
            return Ok(Val::tuple([Val::Bool(false), Val::Int(0)]));
        }
        let done = call(
            world,
            "builtins:int",
            Args::new([item(world, &row, &Val::Int(0)).await?]),
        )
        .await?;
        if ordered(world, &done, &high_water.get(), std::cmp::Ordering::is_ge).await? {
            return Ok(Val::tuple([Val::Bool(false), Val::Int(0)]));
        }
        let nth = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM messages WHERE id > ? AND id <= ? ORDER BY id LIMIT 1 OFFSET ?"), Val::tuple([done.clone(), high_water.get(), op(world, Op::Sub, &chunk.get(), &Val::Int(1)).await?])])).await?, "fetchone", Args::default()).await?;
        let upper = if !nth.is_none() {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &nth, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            high_water.get()
        };
        let mut covered = if !nth.is_none() {
            chunk.get()
        } else {
            Val::Int(0)
        };
        if nth.is_none() && !progress.get().is_none() {
            covered = item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT COUNT(*) FROM messages WHERE id > ? AND id <= ?"),
                                    Val::tuple([done.clone(), upper.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
        }
        let mut each_1 = Each::of(world, &inserts.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sql = thing_2;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([sql.clone(), Val::tuple([done.clone(), upper.clone()])]),
                )
                .await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE state_meta SET value = ? WHERE key = ?"),
                    Val::tuple([
                        call(world, "builtins:str", Args::new([upper.clone()])).await?,
                        text("fts_rebuild_progress"),
                    ]),
                ]),
            )
            .await?;
        Ok(Val::tuple([
            Val::Bool(ordered(world, &upper, &high_water.get(), std::cmp::Ordering::is_lt).await?),
            covered.clone(),
        ]))
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_trash_step`
fn fts_storage_optimizer_fts_teardown_trash_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let progress = locals.take("progress");
        let limit = Shared::of(world.get(&this.get(), "_fts_chunk_rows").await?);
        let mut trash = Val::None;
        let scope_1 = world
            .call(
                &world.get(&this.get(), "_holder").await?,
                "_read_ctx",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
trash = list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE ? ESCAPE '\\'"), Val::tuple([op(world, Op::Add, &world.call(&world.look_up("persistence.sqlite.admin._maintenance:_FTS_TRASH_PREFIX").await?, "replace", Args::new([text("_"), text("\\_")])).await?, &text("%")).await?])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let r = thing_6;
all_4.push(item(world, &r, &Val::Int(0)).await?);
}
all_4 });
if world.is_true(&trash).await? && !progress.is_none() && (!equal(world, &world.get(&progress, "table").await?, &item(world, &trash, &Val::Int(0)).await?).await?) {
world.call(&this.get(), "_fts_teardown_start_table", Args::new([conn.clone(), trash.clone(), progress.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&trash).await? {
            return Ok(Val::Bool(false));
        }
        let tbl = Shared::of(item(world, &trash, &Val::Int(0)).await?);
        let drop = Shared::of(Val::None);
        let do_ = world.closure("persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_trash_step.<locals>._do", &[], fts_storage_optimizer_fts_teardown_trash_step_do, vec![Param { name: "conn", kind: "", default: None }], &[("_drop", &drop), ("limit", &limit), ("self", &this), ("tbl", &tbl)]);
        drop.set(world.closure("persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_trash_step.<locals>._drop", &[], fts_storage_optimizer_fts_teardown_trash_step_drop, vec![Param { name: "conn", kind: "", default: None }, Param { name: "marker_key", kind: "", default: Some(Val::None) }], &[("tbl", &tbl)]));
        let [part_7, part_8] = unpack(
            world,
            &world
                .call(
                    &world.get(&this.get(), "_holder").await?,
                    "_execute_write",
                    Args::new([do_.clone()]),
                )
                .await?,
        )
        .await?;
        let more = part_7;
        let deleted = part_8;
        if !progress.is_none() {
            let own_9 = progress.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_9, "drained").await?,
                &deleted,
            )
            .await?;
            world.set(&own_9, "drained", new).await?;
        }
        call(world, "builtins:bool", Args::new([more.clone()])).await
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_trash_step.<locals>._do`
fn fts_storage_optimizer_fts_teardown_trash_step_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let drop = locals.shared("_drop");
        let limit = locals.shared("limit");
        let this = locals.shared("self");
        let tbl = locals.shared("tbl");
        let pk_info = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("PRAGMA table_info(");
                            shown_4 += &shown(world, &tbl.get(), ' ', "").await?;
                            shown_4.push_str(")");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !(ordered(
                    world,
                    &item(world, &r, &Val::Int(5)).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(Val::tuple([
                    item(world, &r, &Val::Int(1)).await?,
                    world
                        .call(
                            &{
                                let first_5 = item(world, &r, &Val::Int(2)).await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("")
                                }
                            },
                            "upper",
                            Args::default(),
                        )
                        .await?,
                ]));
            }
            all_1
        });
        let key = if world.is_true(&pk_info).await? {
            world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &pk_info).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let [part_9, part_10] = unpack(world, &thing_8).await?;
                            let name = part_9;
                            let _typ = part_10;
                            all_6.push(name.clone());
                        }
                        all_6
                    })]),
                )
                .await?
        } else {
            text("rowid")
        };
        let mut cur = Val::None;
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([pk_info.clone()])).await?,
            &Val::Int(1),
        )
        .await?)
            && (equal(
                world,
                &item(
                    world,
                    &item(world, &pk_info, &Val::Int(0)).await?,
                    &Val::Int(1),
                )
                .await?,
                &text("INTEGER"),
            )
            .await?)
        {
            let marker_key = {
                let mut shown_11 = String::new();
                shown_11.push_str("fts_teardown_");
                shown_11 += &shown(world, &tbl.get(), ' ', "").await?;
                shown_11.push_str("_progress");
                Val::from(shown_11)
            };
            let row = call(
                world,
                "persistence.sqlite.admin._maintenance:_meta_row",
                Args::new([conn.clone(), marker_key.clone()]),
            )
            .await?;
            let high_water = if !row.is_none() {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                Val::Int(0)
            };
            let upper_row = {
                let first_13 = world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    {
                                        let mut shown_14 = String::new();
                                        shown_14.push_str("SELECT ");
                                        shown_14 += &shown(world, &key, ' ', "").await?;
                                        shown_14.push_str(" FROM ");
                                        shown_14 += &shown(world, &tbl.get(), ' ', "").await?;
                                        shown_14.push_str(" WHERE ");
                                        shown_14 += &shown(world, &key, ' ', "").await?;
                                        shown_14.push_str(" > ? ORDER BY ");
                                        shown_14 += &shown(world, &key, ' ', "").await?;
                                        shown_14.push_str(" LIMIT 1 OFFSET ?");
                                        Val::from(shown_14)
                                    },
                                    Val::tuple([
                                        high_water.clone(),
                                        op(world, Op::Sub, &limit.get(), &Val::Int(1)).await?,
                                    ]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_13).await? {
                    first_13
                } else {
                    world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        {
                                            let mut shown_12 = String::new();
                                            shown_12.push_str("SELECT MAX(");
                                            shown_12 += &shown(world, &key, ' ', "").await?;
                                            shown_12.push_str(") FROM ");
                                            shown_12 += &shown(world, &tbl.get(), ' ', "").await?;
                                            shown_12.push_str(" WHERE ");
                                            shown_12 += &shown(world, &key, ' ', "").await?;
                                            shown_12.push_str(" > ?");
                                            Val::from(shown_12)
                                        },
                                        Val::tuple([high_water.clone()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?
                }
            };
            if upper_row.is_none() || (item(world, &upper_row, &Val::Int(0)).await?.is_none()) {
                return Ok(Val::tuple([
                    world
                        .call(
                            &drop.get(),
                            "__call__",
                            Args::new([conn.clone(), marker_key.clone()]),
                        )
                        .await?,
                    Val::Int(0),
                ]));
            }
            let upper = item(world, &upper_row, &Val::Int(0)).await?;
            cur = world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_15 = String::new();
                            shown_15.push_str("DELETE FROM ");
                            shown_15 += &shown(world, &tbl.get(), ' ', "").await?;
                            shown_15.push_str(" WHERE ");
                            shown_15 += &shown(world, &key, ' ', "").await?;
                            shown_15.push_str(" > ? AND ");
                            shown_15 += &shown(world, &key, ' ', "").await?;
                            shown_15.push_str(" <= ?");
                            Val::from(shown_15)
                        },
                        Val::tuple([high_water.clone(), upper.clone()]),
                    ]),
                )
                .await?;
            if ordered(
                world,
                &world.get(&cur, "rowcount").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this.get(), "_holder").await?,
                        "set_meta",
                        Args::new([
                            marker_key.clone(),
                            call(world, "builtins:str", Args::new([upper.clone()])).await?,
                        ])
                        .with("cursor", conn.clone()),
                    )
                    .await?;
            }
            return Ok(Val::tuple([
                Val::Bool(true),
                world.get(&cur, "rowcount").await?,
            ]));
        }
        cur = world
            .call(
                &conn,
                "execute",
                Args::new([{
                    let mut shown_16 = String::new();
                    shown_16.push_str("DELETE FROM ");
                    shown_16 += &shown(world, &tbl.get(), ' ', "").await?;
                    shown_16.push_str(" WHERE (");
                    shown_16 += &shown(world, &key, ' ', "").await?;
                    shown_16.push_str(") IN (SELECT ");
                    shown_16 += &shown(world, &key, ' ', "").await?;
                    shown_16.push_str(" FROM ");
                    shown_16 += &shown(world, &tbl.get(), ' ', "").await?;
                    shown_16.push_str(" LIMIT ");
                    shown_16 += &shown(
                        world,
                        &call(world, "builtins:int", Args::new([limit.get()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_16.push_str(")");
                    Val::from(shown_16)
                }]),
            )
            .await?;
        Ok(Val::tuple([
            if equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(0)).await? {
                world
                    .call(&drop.get(), "__call__", Args::new([conn.clone()]))
                    .await?
            } else {
                Val::Bool(true)
            },
            world.get(&cur, "rowcount").await?,
        ]))
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_trash_step.<locals>._drop`
fn fts_storage_optimizer_fts_teardown_trash_step_drop(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let marker_key = locals.take("marker_key");
        let tbl = locals.shared("tbl");
        world
            .call(
                &conn,
                "execute",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("DROP TABLE IF EXISTS ");
                    shown_1 += &shown(world, &tbl.get(), ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        if !marker_key.is_none() {
            call(
                world,
                "persistence.sqlite.admin._maintenance:_delete_meta",
                Args::new([conn.clone(), marker_key.clone()]),
            )
            .await?;
        }
        world
            .call(
                &world
                    .look_up("persistence.sqlite.admin._maintenance:logger")
                    .await?,
                "info",
                Args::new([text("Old FTS shadow table %s torn down."), tbl.get()]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_start_table`
fn fts_storage_optimizer_fts_teardown_start_table(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        let trash = locals.take("trash");
        let progress = locals.take("progress");
        let tbl = item(world, &trash, &Val::Int(0)).await?;
        let marker = call(
            world,
            "persistence.sqlite.admin._maintenance:_meta_row",
            Args::new([conn.clone(), {
                let mut shown_1 = String::new();
                shown_1.push_str("fts_teardown_");
                shown_1 += &shown(world, &tbl, ' ', "").await?;
                shown_1.push_str("_progress");
                Val::from(shown_1)
            }]),
        )
        .await?;
        let [part_2, part_3] = unpack(
            world,
            &if !marker.is_none() {
                Val::tuple([
                    text("WHERE rowid > ?"),
                    Val::tuple([call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &marker, &Val::Int(0)).await?]),
                    )
                    .await?]),
                ])
            } else {
                Val::tuple([text(""), Val::tuple([])])
            },
        )
        .await?;
        let where_ = part_2;
        let params = part_3;
        let table_count = {
            let first_4 = world.get(&progress, "table_count").await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(world, "builtins:len", Args::new([trash.clone()])).await?
            }
        };
        let total = if world
            .is_true(&world.get(&progress, "counted").await?)
            .await?
        {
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
                                    Args::new([
                                        {
                                            let mut shown_5 = String::new();
                                            shown_5.push_str("SELECT COUNT(*) FROM ");
                                            shown_5 += &shown(world, &tbl, ' ', "").await?;
                                            shown_5.push_str(" ");
                                            shown_5 += &shown(world, &where_, ' ', "").await?;
                                            Val::from(shown_5)
                                        },
                                        params.clone(),
                                    ]),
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
            .await?
        } else {
            Val::Int(0)
        };
        let [part_6, part_7, part_8] = unpack(
            world,
            &Val::tuple([table_count.clone(), total.clone(), Val::Int(0)]),
        )
        .await?;
        world.set(&progress, "table_count", part_6).await?;
        world.set(&progress, "total", part_7).await?;
        world.set(&progress, "drained", part_8).await?;
        world
            .set(
                &progress,
                "table_index",
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(1),
                        op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Sub,
                                &table_count,
                                &call(world, "builtins:len", Args::new([trash.clone()])).await?,
                            )
                            .await?,
                            &Val::Int(1),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_fts_chunk_rows",
                world.get(&this, "_FTS_REBUILD_CHUNK_ROWS").await?,
            )
            .await?;
        world.set(&progress, "table", tbl.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._reseed_missing_progress`
fn fts_storage_optimizer_reseed_missing_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        if call(
            world,
            "persistence.sqlite.admin._maintenance:_meta_row",
            Args::new([conn.clone(), text("fts_rebuild_progress")]),
        )
        .await?
        .is_none()
        {
            if !(world
                .is_true(
                    &world
                        .call(&this, "_fts_index_known_empty", Args::new([conn.clone()]))
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &this,
                        "_reset_fts_index_to_empty",
                        Args::new([conn.clone()]),
                    )
                    .await?;
            }
            world
                .call(
                    &world.get(&this, "_holder").await?,
                    "set_meta",
                    Args::new([text("fts_rebuild_progress"), text("0")])
                        .with("cursor", conn.clone()),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_index_known_empty`
fn fts_storage_optimizer_fts_index_known_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &call(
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
                                            Args::new([text(
                                                "SELECT COUNT(*) FROM messages_fts_docsize",
                                            )]),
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
                    &Val::Int(0),
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._reset_fts_index_to_empty`
fn fts_storage_optimizer_reset_fts_index_to_empty(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("messages_fts"), text("messages_fts_trigram")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let tbl = thing_2;
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.look_up("sqlite3:OperationalError").await?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("INSERT INTO ");
                            shown_5 += &shown(world, &tbl, ' ', "").await?;
                            shown_5.push_str("(");
                            shown_5 += &shown(world, &tbl, ' ', "").await?;
                            shown_5.push_str(") VALUES('delete-all')");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._seed_fts_rebuild_markers`
fn fts_storage_optimizer_seed_fts_rebuild_markers(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        let force = locals.take("force");
        let existing_hw = call(
            world,
            "persistence.sqlite.admin._maintenance:_meta_row",
            Args::new([conn.clone(), text("fts_rebuild_high_water")]),
        )
        .await?;
        if !existing_hw.is_none() && !world.is_true(&force).await? {
            world
                .call(&this, "_reseed_missing_progress", Args::new([conn.clone()]))
                .await?;
            return call(
                world,
                "builtins:int",
                Args::new([item(world, &existing_hw, &Val::Int(0)).await?]),
            )
            .await;
        }
        let hw = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("SELECT COALESCE(MAX(id), 0) FROM messages")]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        world
            .call(
                &world.get(&this, "_holder").await?,
                "set_meta",
                Args::new([
                    text("fts_rebuild_high_water"),
                    call(world, "builtins:str", Args::new([hw.clone()])).await?,
                ])
                .with("cursor", conn.clone()),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_holder").await?,
                "set_meta",
                Args::new([text("fts_rebuild_progress"), text("0")]).with("cursor", conn.clone()),
            )
            .await?;
        call(world, "builtins:int", Args::new([hw.clone()])).await
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._repair_optimize_bookkeeping`
fn fts_storage_optimizer_repair_optimize_bookkeeping(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let holder = Shared::of(world.get(&this.get(), "_holder").await?);
        let do_ = world.closure("persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._repair_optimize_bookkeeping.<locals>._do", &[], fts_storage_optimizer_repair_optimize_bookkeeping_do, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("self", &this)]);
        world
            .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._repair_optimize_bookkeeping.<locals>._do`
fn fts_storage_optimizer_repair_optimize_bookkeeping_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let this = locals.shared("self");
        if !call(
            world,
            "persistence.sqlite.admin._maintenance:_meta_row",
            Args::new([conn.clone(), text("fts_rebuild_high_water")]),
        )
        .await?
        .is_none()
        {
            world
                .call(
                    &this.get(),
                    "_reseed_missing_progress",
                    Args::new([conn.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.admin._maintenance:_db_has_legacy_inline_fts",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.admin._maintenance:_fts_external_index_empty_with_messages",
                    Args::new([holder.get(), conn.clone()]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "persistence.sqlite.admin._maintenance:_delete_meta",
                Args::new([conn.clone(), text("fts_storage_version")]),
            )
            .await?;
            world
                .call(
                    &this.get(),
                    "_seed_fts_rebuild_markers",
                    Args::new([conn.clone()]).with("force", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.fts_optimize_available`
fn fts_storage_optimizer_fts_optimize_available(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world.get(&this, "_holder").await?;
        if !(world
            .is_true(&world.get(&holder, "_fts_enabled").await?)
            .await?)
            || world
                .is_true(&world.get(&holder, "read_only").await?)
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
return Ok(Flow::Return({ let first_6 = call(world, "persistence.sqlite.admin._maintenance:_db_needs_fts_storage_upgrade", Args::new([world.call(&conn, "cursor", Args::default()).await?])).await?;
if world.is_true(&first_6).await? { first_6 } else { { let first_5 = Val::Bool(!call(world, "persistence.sqlite.admin._maintenance:_meta_row", Args::new([conn.clone(), text("fts_rebuild_high_water")])).await?.is_none());
if world.is_true(&first_5).await? { first_5 } else { { let first_4 = call(world, "persistence.sqlite.admin._maintenance:_has_fts_trash", Args::new([holder.clone(), conn.clone()])).await?;
if world.is_true(&first_4).await? { first_4 } else { call(world, "persistence.sqlite.admin._maintenance:_fts_external_index_empty_with_messages", Args::new([holder.clone(), conn.clone()])).await? } } } } } }));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._demote_legacy_fts_to_trash`
fn fts_storage_optimizer_demote_legacy_fts_to_trash(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let holder = world.get(&this.get(), "_holder").await?;
        let stage = world.closure("persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._demote_legacy_fts_to_trash.<locals>._stage", &[], fts_storage_optimizer_demote_legacy_fts_to_trash_stage, vec![Param { name: "conn", kind: "", default: None }], &[("self", &this)]);
        let hw = call(
            world,
            "builtins:int",
            Args::new([world
                .call(&holder, "_execute_write", Args::new([stage.clone()]))
                .await?]),
        )
        .await?;
        world
            .call(
                &this.get(),
                "_ensure_v23_fts_tables",
                Args::new([text(
                    "failed to create v23 messages_fts during optimize-storage demote",
                )]),
            )
            .await?;
        Ok(hw.clone())
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._demote_legacy_fts_to_trash.<locals>._stage`
fn fts_storage_optimizer_demote_legacy_fts_to_trash_stage(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let this = locals.shared("self");
        call(
            world,
            "persistence.sqlite.admin._maintenance:_drop_fts_triggers",
            Args::new([conn.clone()]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text("DROP VIEW IF EXISTS messages_fts_trigram_src")]),
            )
            .await?;
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name IN ('messages_fts', 'messages_fts_trigram') AND sql LIKE 'CREATE VIRTUAL TABLE%' LIMIT 1")])).await?, "fetchone", Args::default()).await?).await? {
world.call(&conn, "execute", Args::new([text("PRAGMA writable_schema=ON")])).await?;
world.call(&conn, "execute", Args::new([text("DELETE FROM sqlite_master WHERE type = 'table' AND name IN ('messages_fts', 'messages_fts_trigram') AND sql LIKE 'CREATE VIRTUAL TABLE%'")])).await?;
world.call(&conn, "execute", Args::new([text("PRAGMA writable_schema=RESET")])).await?;
let mut each_1 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type = 'table' AND (name LIKE 'messages_fts_%' ESCAPE '\\' OR name LIKE 'messages_fts_trigram_%' ESCAPE '\\')")])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_2) = each_1.next(world).await? {
let row = thing_2;
world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("ALTER TABLE ");
shown_3 += &shown(world, &item(world, &row, &Val::Int(0)).await?, ' ', "").await?;
shown_3.push_str(" RENAME TO fts_v22_trash_");
shown_3 += &shown(world, &item(world, &row, &Val::Int(0)).await?, ' ', "").await?;
Val::from(shown_3) }])).await?;
}
}
        let hw = world
            .call(
                &this.get(),
                "_seed_fts_rebuild_markers",
                Args::new([conn.clone()]).with("force", Val::Bool(true)),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.admin._maintenance:_delete_meta",
            Args::new([conn.clone(), text("fts_optimize_available")]),
        )
        .await?;
        Ok(hw.clone())
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._ensure_v23_fts_tables`
fn fts_storage_optimizer_ensure_v23_fts_tables(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failure_message = locals.take("failure_message");
        let holder = world.get(&this, "_holder").await?;
        let scope_1 = world.get(&holder, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = world.get(&holder, "_conn").await?;
            if conn.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "sqlite3:ProgrammingError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("SessionDB for ");
                            shown_3 +=
                                &shown(world, &world.get(&holder, "db_path").await?, ' ', "")
                                    .await?;
                            shown_3.push_str(" is closed");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let cursor = world.call(&conn, "cursor", Args::default()).await?;
            let base_ok = call(
                world,
                "persistence.sqlite.admin._maintenance:_ensure_fts_schema",
                Args::new([
                    holder.clone(),
                    cursor.clone(),
                    text("messages_fts"),
                    world
                        .look_up("persistence.sqlite.admin._maintenance:FTS_SQL")
                        .await?,
                ]),
            )
            .await?;
            let trigram_ok = call(
                world,
                "persistence.sqlite.admin._maintenance:_ensure_fts_schema",
                Args::new([
                    holder.clone(),
                    cursor.clone(),
                    text("messages_fts_trigram"),
                    world
                        .look_up("persistence.sqlite.admin._maintenance:FTS_TRIGRAM_SQL")
                        .await?,
                ]),
            )
            .await?;
            world
                .set(
                    &holder,
                    "_trigram_available",
                    call(world, "builtins:bool", Args::new([trigram_ok.clone()])).await?,
                )
                .await?;
            if !world.is_true(&base_ok).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "sqlite3:OperationalError",
                        Args::new([failure_message.clone()]),
                    )
                    .await?,
                )
                .await);
            }
            world.call(&conn, "commit", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._optimize_drive`
fn fts_storage_optimizer_optimize_drive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let step = locals.take("step");
        let info = locals.take("info");
        let emit = locals.take("emit");
        let watch = locals.take("watch");
        world
            .set(
                &this,
                "_fts_chunk_rows",
                world.get(&this, "_FTS_REBUILD_CHUNK_ROWS").await?,
            )
            .await?;
        let mut failures = Val::Int(0);
        let mut more = Val::None;
        let mut exc = Val::None;
        loop {
            let t0 = call(world, "time:monotonic", Args::default()).await?;
            let mut done_1 = block(async {
                more = world.call(&step, "__call__", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
failures = change(world, Op::Add, &failures, &Val::Int(1)).await?;
if ordered(world, &failures, &world.look_up("persistence.sqlite.admin._maintenance:_OPTIMIZE_CHUNK_ATTEMPTS").await?, std::cmp::Ordering::is_ge).await? {
return Err(error_2.clone());
}
world.call(&world.look_up("persistence.sqlite.admin._maintenance:logger").await?, "warning", Args::new([text("FTS optimize chunk failed (attempt %d, retrying): %s"), failures.clone(), exc.clone()])).await?;
call(world, "time:sleep", Args::new([op(world, Op::Mul, &Val::Float(0.25), &failures).await?])).await?;
return Ok(Flow::Continue);
}).await;
                }
            }
            match done_1? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            failures = Val::Int(0);
            if !world.is_true(&more).await? {
                return Ok(Val::None);
            }
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    op(
                        world,
                        Op::Sub,
                        &call(world, "time:monotonic", Args::default()).await?,
                        &t0,
                    )
                    .await?,
                    world.get(&watch, "held").await?,
                ]),
            )
            .await?;
            let cost = part_3;
            let paced = part_4;
            if !info.is_none() {
                world
                    .call(
                        &emit,
                        "__call__",
                        Args::new([{
                            let new_5 = NewDict::default();
                            new_5
                                .all(
                                    &world.call(&info, "__call__", Args::default()).await?,
                                    world,
                                )
                                .await?;
                            new_5.put(text("paced"), paced.clone());
                            new_5.done()
                        }]),
                    )
                    .await?;
            }
            let target = if world.is_true(&paced).await? {
                world.get(&this, "_FTS_REBUILD_PACED_TARGET_S").await?
            } else {
                world.get(&this, "_FTS_REBUILD_CHUNK_TARGET_S").await?
            };
            world
                .set(
                    &this,
                    "_fts_chunk_rows",
                    world
                        .call(
                            &this,
                            "_next_chunk_rows",
                            Args::new([
                                world.get(&this, "_fts_chunk_rows").await?,
                                cost.clone(),
                                target.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
            if world.is_true(&paced).await? {
                call(
                    world,
                    "time:sleep",
                    Args::new([call(
                        world,
                        "builtins:max",
                        Args::new([
                            world.get(&this, "_FTS_REBUILD_MIN_PAUSE").await?,
                            op(
                                world,
                                Op::Mul,
                                &cost,
                                &world.get(&this, "_FTS_REBUILD_DUTY_FACTOR").await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            }
        }
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._optimize_vacuum`
fn fts_storage_optimizer_optimize_vacuum(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tick = locals.shared("tick");
        let holder = world.get(&this, "_holder").await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                Val::None,
                call(world, "threading:Event", Args::default()).await?,
            ]),
        )
        .await?;
        let mut ticker = part_1;
        let stop = Shared::of(part_2);
        let mut conn = Val::None;
        if !tick.get().is_none() {
            let mut page_size = Val::None;
            let mut pages = Val::None;
            let mut free = Val::None;
            let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                conn = entered_5;
                let [part_10, part_11, part_12] = unpack(
                    world,
                    &world
                        .iterator(&list({
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(
                                world,
                                &Val::tuple([
                                    text("page_size"),
                                    text("page_count"),
                                    text("freelist_count"),
                                ]),
                            )
                            .await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let p = thing_8;
                                all_6.push(
                                    item(
                                        world,
                                        &world
                                            .call(
                                                &world
                                                    .call(
                                                        &conn,
                                                        "execute",
                                                        Args::new([{
                                                            let mut shown_9 = String::new();
                                                            shown_9.push_str("PRAGMA ");
                                                            shown_9 +=
                                                                &shown(world, &p, ' ', "").await?;
                                                            Val::from(shown_9)
                                                        }]),
                                                    )
                                                    .await?,
                                                "fetchone",
                                                Args::default(),
                                            )
                                            .await?,
                                        &Val::Int(0),
                                    )
                                    .await?,
                                );
                            }
                            all_6
                        }))
                        .await?,
                )
                .await?;
                page_size = part_10;
                pages = part_11;
                free = part_12;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            let state = Shared::of(
                call(
                    world,
                    "persistence.sqlite.admin._maintenance:_VacuumProgress",
                    Args::default()
                        .with("size_bytes", op(world, Op::Mul, &pages, &page_size).await?)
                        .with(
                            "estimated_bytes",
                            op(
                                world,
                                Op::Mul,
                                &op(world, Op::Sub, &pages, &free).await?,
                                &page_size,
                            )
                            .await?,
                        ),
                )
                .await?,
            );
            let tick_2 = world.closure("persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._optimize_vacuum.<locals>._tick", &[], fts_storage_optimizer_optimize_vacuum_tick, vec![], &[("state", &state), ("stop", &stop), ("tick", &tick)]);
            ticker = call(
                world,
                "threading:Thread",
                Args::default()
                    .with(
                        "target",
                        world
                            .get(
                                &call(world, "contextvars:copy_context", Args::default()).await?,
                                "run",
                            )
                            .await?,
                    )
                    .with("args", Val::tuple([tick_2.clone()]))
                    .with("name", text("optimize-vacuum-ticker"))
                    .with("daemon", Val::Bool(true)),
            )
            .await?;
            world.call(&ticker, "start", Args::default()).await?;
        }
        let mut vacuum_ok = Val::None;
        let mut exc = Val::None;
        let mut done_13 = block(async {
            let scope_14 = world.get(&holder, "_lock").await?;
            enter(world, &scope_14).await?;
            let done_15 = block(async {
                conn = world.get(&holder, "_conn").await?;
                if conn.is_none() {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "sqlite3:ProgrammingError",
                            Args::new([{
                                let mut shown_16 = String::new();
                                shown_16.push_str("SessionDB for ");
                                shown_16 +=
                                    &shown(world, &world.get(&holder, "db_path").await?, ' ', "")
                                        .await?;
                                shown_16.push_str(" is closed");
                                Val::from(shown_16)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(&conn, "execute", Args::new([text("VACUUM")]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_14, done_15).await?;
            vacuum_ok = Val::Bool(true);
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_13 {
            let error_17 = error_17.clone();
            if takes(
                world,
                &error_17,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                exc = Val::from(error_17.clone());
                done_13 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._maintenance:logger")
                                .await?,
                            "warning",
                            Args::new([text("VACUUM after FTS optimize failed: %s"), exc.clone()]),
                        )
                        .await?;
                    vacuum_ok = Val::Bool(false);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        block(async {
            world.call(&stop.get(), "set", Args::default()).await?;
            if !ticker.is_none() {
                world.call(&ticker, "join", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_13?;
        let mut done_19 = block(async {
            let scope_20 = world.get(&holder, "_lock").await?;
            enter(world, &scope_20).await?;
            let done_21 = block(async {
                if !world.get(&holder, "_conn").await?.is_none() {
                    world
                        .call(
                            &world.get(&holder, "_conn").await?,
                            "execute",
                            Args::new([text("PRAGMA wal_checkpoint(PASSIVE)")]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_20, done_21).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_22) = &done_19 {
            let error_22 = error_22.clone();
            if takes(world, &error_22, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_22.clone());
                done_19 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._maintenance:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("WAL checkpoint (PASSIVE) after optimize VACUUM failed: %s"),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_19?;
        Ok(vacuum_ok.clone())
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._optimize_vacuum.<locals>._tick`
fn fts_storage_optimizer_optimize_vacuum_tick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.shared("state");
        let stop = locals.shared("stop");
        let tick = locals.shared("tick");
        world
            .call(
                &tick.get(),
                "__call__",
                Args::new([world.call(&state.get(), "info", Args::default()).await?]),
            )
            .await?;
        while !(world
            .is_true(
                &world
                    .call(
                        &stop.get(),
                        "wait",
                        Args::new([world
                            .look_up("persistence.sqlite.admin._maintenance:_VACUUM_TICK_S")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &tick.get(),
                    "__call__",
                    Args::new([world.call(&state.get(), "info", Args::default()).await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._optimize_settle`
fn fts_storage_optimizer_optimize_settle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let conn = locals.take("conn");
        let holder = world.get(&this, "_holder").await?;
        if !call(
            world,
            "persistence.sqlite.admin._maintenance:_meta_row",
            Args::new([conn.clone(), text("fts_rebuild_high_water")]),
        )
        .await?
        .is_none()
        {
            return Ok(text("backfill_incomplete"));
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.admin._maintenance:_has_fts_trash",
                    Args::new([holder.clone(), conn.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("teardown_incomplete"));
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.admin._maintenance:_fts_external_index_empty_with_messages",
                    Args::new([holder.clone(), conn.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("backfill_incomplete"));
        }
        let current = call(
            world,
            "persistence.sqlite.admin._maintenance:fts_layout_current",
            Args::new([conn.clone()]),
        )
        .await?;
        if !world.is_true(&current).await?
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.admin._maintenance:fts_layout_drift",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(text("layout_drift"));
        }
        if world.is_true(&current).await? {
            world
                .call(
                    &holder,
                    "set_meta",
                    Args::new([
                        text("fts_storage_version"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .look_up(
                                    "persistence.sqlite.admin._maintenance:FTS_STORAGE_VERSION",
                                )
                                .await?]),
                        )
                        .await?,
                    ])
                    .with("cursor", conn.clone()),
                )
                .await?;
        }
        call(
            world,
            "persistence.sqlite.admin._maintenance:_delete_meta",
            Args::new([conn.clone(), text("fts_optimize_available")]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE schema_version SET version = ? WHERE version < ?"),
                    Val::tuple([
                        world
                            .look_up("persistence.sqlite.admin._maintenance:SCHEMA_VERSION")
                            .await?,
                        world
                            .look_up("persistence.sqlite.admin._maintenance:SCHEMA_VERSION")
                            .await?,
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.optimize_fts_storage`
fn fts_storage_optimizer_optimize_fts_storage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let progress_cb = locals.take("progress_cb");
        let vacuum = locals.take("vacuum");
        let holder = world.get(&this, "_holder").await?;
        if !(world
            .is_true(&world.get(&holder, "_fts_enabled").await?)
            .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("ok"), Val::Bool(false));
                new_1.put(text("reason"), text("fts5_unavailable"));
                new_1.done()
            });
        }
        if world
            .is_true(&world.get(&holder, "read_only").await?)
            .await?
        {
            return Ok({
                let new_2 = NewDict::default();
                new_2.put(text("ok"), Val::Bool(false));
                new_2.put(text("reason"), text("read_only"));
                new_2.done()
            });
        }
        world
            .call(&this, "_repair_optimize_bookkeeping", Args::default())
            .await?;
        let mut conn = Val::None;
        let mut needs_storage_upgrade = Val::None;
        let scope_3 = world.get(&holder, "_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            conn = world.get(&holder, "_conn").await?;
            if conn.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "sqlite3:ProgrammingError",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("SessionDB for ");
                            shown_5 +=
                                &shown(world, &world.get(&holder, "db_path").await?, ' ', "")
                                    .await?;
                            shown_5.push_str(" is closed");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            needs_storage_upgrade = call(
                world,
                "persistence.sqlite.admin._maintenance:_db_needs_fts_storage_upgrade",
                Args::new([world.call(&conn, "cursor", Args::default()).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_3, done_4).await?;
        let pending = Val::Bool(
            !world
                .call(
                    &holder,
                    "get_meta",
                    Args::new([text("fts_rebuild_high_water")]),
                )
                .await?
                .is_none(),
        );
        if world.is_true(&needs_storage_upgrade).await? && !world.is_true(&pending).await? {
            world
                .call(&this, "_demote_legacy_fts_to_trash", Args::default())
                .await?;
        } else if world.is_true(&pending).await? && !world.is_true(&needs_storage_upgrade).await? {
            world
                .call(
                    &this,
                    "_ensure_v23_fts_tables",
                    Args::new([text(
                        "failed to re-create v23 messages_fts on optimize-storage resume",
                    )]),
                )
                .await?;
        }
        let emit = {
            let first_6 = progress_cb.clone();
            if world.is_true(&first_6).await? {
                first_6
            } else {
                world.closure("persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.optimize_fts_storage.<locals>.<lambda>", &[], fts_storage_optimizer_optimize_fts_storage_lambda, vec![Param { name: "_info", kind: "", default: None }], &[])
            }
        };
        let teardown = call(
            world,
            "persistence.sqlite.admin._maintenance:_TeardownProgress",
            Args::default().with("counted", Val::Bool(!progress_cb.is_none())),
        )
        .await?;
        let scope_7 = call(
            world,
            "persistence.sqlite.admin._maintenance:_HolderWatch",
            Args::new([
                world.get(&holder, "_foreign_state_db_holders").await?,
                world
                    .look_up("persistence.sqlite.admin._maintenance:_HOLDER_SCAN_INTERVAL_S")
                    .await?,
            ]),
        )
        .await?;
        let entered_9 = enter(world, &scope_7).await?;
        let done_8 = block(async {
            let watch = entered_9;
            let bf = if world.is_true(&progress_cb).await? {
                call(
                    world,
                    "persistence.sqlite.admin._maintenance:_backfill_progress",
                    Args::new([holder.clone(), text("backfill")]),
                )
                .await?
            } else {
                Val::None
            };
            if !bf.is_none() {
                world
                    .call(
                        &emit,
                        "__call__",
                        Args::new([{
                            let new_10 = NewDict::default();
                            new_10
                                .all(&world.call(&bf, "info", Args::default()).await?, world)
                                .await?;
                            new_10.put(text("paced"), world.get(&watch, "held").await?);
                            new_10.done()
                        }]),
                    )
                    .await?;
            }
            let step = if world.is_true(&bf).await? {
                call(
                    world,
                    "persistence.sqlite.admin._maintenance:partial",
                    Args::new([world.get(&this, "fts_rebuild_step").await?, bf.clone()]),
                )
                .await?
            } else {
                world.get(&this, "fts_rebuild_step").await?
            };
            world
                .call(
                    &this,
                    "_optimize_drive",
                    Args::new([
                        step.clone(),
                        if world.is_true(&bf).await? {
                            world.get(&bf, "info").await?
                        } else {
                            Val::None
                        },
                        emit.clone(),
                        watch.clone(),
                    ]),
                )
                .await?;
            world
                .call(
                    &this,
                    "_optimize_drive",
                    Args::new([
                        call(
                            world,
                            "persistence.sqlite.admin._maintenance:partial",
                            Args::new([
                                world.get(&this, "_fts_teardown_trash_step").await?,
                                teardown.clone(),
                            ]),
                        )
                        .await?,
                        world.get(&teardown, "info").await?,
                        emit.clone(),
                        watch.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_7, done_8).await?;
        let mut still_pending = Val::None;
        let mut still_trash = Val::None;
        let mut empty_index = Val::None;
        let scope_11 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_13 = enter(world, &scope_11).await?;
        let done_12 = block(async {
            conn = entered_13;
            still_pending = Val::Bool(
                !call(
                    world,
                    "persistence.sqlite.admin._maintenance:_meta_row",
                    Args::new([conn.clone(), text("fts_rebuild_high_water")]),
                )
                .await?
                .is_none(),
            );
            still_trash = call(
                world,
                "persistence.sqlite.admin._maintenance:_has_fts_trash",
                Args::new([holder.clone(), conn.clone()]),
            )
            .await?;
            empty_index = call(
                world,
                "persistence.sqlite.admin._maintenance:_fts_external_index_empty_with_messages",
                Args::new([holder.clone(), conn.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_11, done_12).await?;
        if world.is_true(&still_pending).await?
            || world.is_true(&still_trash).await?
            || world.is_true(&empty_index).await?
        {
            let reason =
                if world.is_true(&still_pending).await? || world.is_true(&empty_index).await? {
                    text("backfill_incomplete")
                } else {
                    text("teardown_incomplete")
                };
            world.call(&world.look_up("persistence.sqlite.admin._maintenance:logger").await?, "warning", Args::new([text("FTS storage optimization did not settle (%s): pending=%s trash=%s empty_index=%s"), reason.clone(), still_pending.clone(), still_trash.clone(), empty_index.clone()])).await?;
            return Ok({
                let new_14 = NewDict::default();
                new_14.put(text("ok"), Val::Bool(false));
                new_14.put(text("reason"), reason.clone());
                new_14.put(text("vacuumed"), Val::None);
                new_14.done()
            });
        }
        let [part_15, part_16] = unpack(world, &Val::tuple([Val::None, Val::Bool(false)])).await?;
        let mut vacuum_ok = part_15;
        let mut vacuum_skipped = part_16;
        if world.is_true(&vacuum).await?
            && world
                .is_true(
                    &world
                        .call(&holder, "_foreign_state_db_holders", Args::default())
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.admin._maintenance:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("Skipping VACUUM after FTS optimize: another process is using %s"),
                        world.get(&holder, "db_path").await?,
                    ]),
                )
                .await?;
            let [part_17, part_18] =
                unpack(world, &Val::tuple([Val::Bool(false), Val::Bool(true)])).await?;
            vacuum_ok = part_17;
            vacuum_skipped = part_18;
        } else if world.is_true(&vacuum).await? {
            vacuum_ok = world
                .call(&this, "_optimize_vacuum", Args::new([progress_cb.clone()]))
                .await?;
        }
        let refusal = world
            .call(
                &holder,
                "_execute_write",
                Args::new([world.get(&this, "_optimize_settle").await?]),
            )
            .await?;
        if !refusal.is_none() {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.admin._maintenance:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("FTS storage optimization settle refused (%s)"),
                        refusal.clone(),
                    ]),
                )
                .await?;
            return Ok({
                let new_19 = NewDict::default();
                new_19.put(text("ok"), Val::Bool(false));
                new_19.put(text("reason"), refusal.clone());
                new_19.put(text("vacuumed"), vacuum_ok.clone());
                new_19.done()
            });
        }
        world
            .call(
                &emit,
                "__call__",
                Args::new([{
                    let new_20 = NewDict::default();
                    new_20.put(text("phase"), text("done"));
                    new_20.put(text("percent"), Val::Int(100));
                    new_20.put(text("indexed"), Val::Int(0));
                    new_20.put(text("total"), Val::Int(0));
                    new_20.done()
                }]),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("persistence.sqlite.admin._maintenance:logger")
                    .await?,
                "info",
                Args::new([
                    text("FTS storage optimization complete (layout v%d)."),
                    world
                        .look_up("persistence.sqlite.admin._maintenance:FTS_STORAGE_VERSION")
                        .await?,
                ]),
            )
            .await?;
        Ok({
            let new_21 = NewDict::default();
            new_21.put(text("ok"), Val::Bool(true));
            new_21.put(text("vacuumed"), vacuum_ok.clone());
            new_21
                .all(
                    &if world.is_true(&vacuum_skipped).await? {
                        {
                            let new_22 = NewDict::default();
                            new_22.put(text("vacuum_skipped"), text("in_use"));
                            new_22.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_21.done()
        })
    })
}

/// `persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.optimize_fts_storage.<locals>.<lambda>`
fn fts_storage_optimizer_optimize_fts_storage_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.vacuum`
fn maintenance_admin_vacuum(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world
            .call(&this, "_writer", Args::new([text("vacuum")]))
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            world
                .call(&holder, "_raise_if_db_corrupt", Args::default())
                .await?;
            let mut optimized = Val::Int(0);
            let mut done_4 = block(async {
                optimized = call(
                    world,
                    "persistence.sqlite.admin._maintenance:_optimize_fts",
                    Args::new([holder.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_5.clone());
                    done_4 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("persistence.sqlite.admin._maintenance:logger")
                                    .await?,
                                "warning",
                                Args::new([
                                    text("FTS optimize before VACUUM failed: %s"),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_4?;
            let scope_6 = world.get(&holder, "_lock").await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                world
                    .call(&holder, "_raise_if_db_replaced", Args::default())
                    .await?;
                let conn = if !world.get(&holder, "_conn").await?.is_none() {
                    world.get(&holder, "_conn").await?
                } else {
                    world
                        .call(
                            &holder,
                            "_reopen_after_close_locked",
                            Args::default().with("context", text("write")),
                        )
                        .await?
                };
                call(
                    world,
                    "persistence.sqlite.admin._maintenance:_try_checkpoint",
                    Args::new([
                        holder.clone(),
                        text("PASSIVE"),
                        text("WAL checkpoint (PASSIVE) before VACUUM failed: %s"),
                    ]),
                )
                .await?;
                world
                    .call(&conn, "execute", Args::new([text("VACUUM")]))
                    .await?;
                call(
                    world,
                    "persistence.sqlite.admin._maintenance:_try_checkpoint",
                    Args::new([
                        holder.clone(),
                        text("TRUNCATE"),
                        text("WAL checkpoint (TRUNCATE) after VACUUM failed: %s"),
                    ]),
                )
                .await?;
                world
                    .call(&holder, "_record_db_file_identity", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_6, done_7).await?;
            return Ok(Flow::Return(optimized.clone()));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin._page_pragmas`
fn maintenance_admin_page_pragmas(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let names = locals.take("names");
        let fail_msg = locals.take("fail_msg");
        let mut done_1 = block(async {
            let scope_2 = world.call(&this, "_reader", Args::default()).await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let holder = entered_4;
                let scope_5 = world.call(&holder, "_read_ctx", Args::default()).await?;
                let entered_7 = enter(world, &scope_5).await?;
                let done_6 = block(async {
                    let conn = entered_7;
                    if world.get(&holder, "_conn").await?.is_none() {
                        return Ok(Flow::Return(Val::None));
                    }
                    return Ok(Flow::Return(list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(world, &names).await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let name = thing_10;
                            all_8.push(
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
                                                            let mut shown_11 = String::new();
                                                            shown_11.push_str("PRAGMA ");
                                                            shown_11 +=
                                                                &shown(world, &name, ' ', "")
                                                                    .await?;
                                                            Val::from(shown_11)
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
                        all_8
                    })));
                })
                .await;
                match leave(world, &scope_5, done_6).await? {
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Next | Flow::Break | Flow::Continue => {}
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_1 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_12.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.admin._maintenance:logger")
                                .await?,
                            "debug",
                            Args::new([fail_msg.clone(), exc.clone()]),
                        )
                        .await?;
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

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.logical_size_bytes`
fn maintenance_admin_logical_size_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let values = world
            .call(
                &this,
                "_page_pragmas",
                Args::new([
                    Val::tuple([text("page_count"), text("page_size")]),
                    text("Could not read logical DB size: %s"),
                ]),
            )
            .await?;
        Ok(if values.is_none() {
            Val::None
        } else {
            op(
                world,
                Op::Mul,
                &item(world, &values, &Val::Int(0)).await?,
                &item(world, &values, &Val::Int(1)).await?,
            )
            .await?
        })
    })
}

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.freelist_ratio`
fn maintenance_admin_freelist_ratio(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let values = world
            .call(
                &this,
                "_page_pragmas",
                Args::new([
                    Val::tuple([text("page_count"), text("freelist_count")]),
                    text("Could not read freelist ratio: %s"),
                ]),
            )
            .await?;
        Ok(if values.is_none() {
            Val::None
        } else {
            if ordered(
                world,
                &item(world, &values, &Val::Int(0)).await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                op(
                    world,
                    Op::Div,
                    &item(world, &values, &Val::Int(1)).await?,
                    &item(world, &values, &Val::Int(0)).await?,
                )
                .await?
            } else {
                Val::Float(0.0)
            }
        })
    })
}

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.vacuum_blockers`
fn maintenance_admin_vacuum_blockers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut in_process = Val::None;
        let scope_1 = world
            .call(&this, "_writer", Args::new([text("vacuum")]))
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let writer = entered_3;
            in_process = call(
                world,
                "persistence.sqlite.admin._maintenance:in_process_state_db_holders",
                Args::new([world.get(&this, "db_path").await?]).with("exclude", writer.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([op(
                world,
                Op::Add,
                &call(
                    world,
                    "persistence.sqlite.admin._maintenance:foreign_state_db_holders",
                    Args::new([world.get(&this, "db_path").await?]),
                )
                .await?,
                &in_process,
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.try_acquire_auto_maintenance_lock`
fn maintenance_admin_try_acquire_auto_maintenance_lock(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.admin._maintenance:_try_acquire_auto_maintenance_lock",
            Args::new([world.get(&this, "db_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.release_auto_maintenance_lock`
fn maintenance_admin_release_auto_maintenance_lock(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        call(
            world,
            "persistence.sqlite.admin._maintenance:_release_auto_maintenance_lock",
            Args::new([handle.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.fts_optimize_available`
fn maintenance_admin_fts_optimize_available(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.call(&this, "_reader", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer",
                            Args::new([holder.clone()]),
                        )
                        .await?,
                        "fts_optimize_available",
                        Args::default(),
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

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.optimize_fts_storage`
fn maintenance_admin_optimize_fts_storage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let progress_cb = locals.take("progress_cb");
        let vacuum = locals.take("vacuum");
        let scope_1 = world.call(&this, "_reader", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer",
                            Args::new([holder.clone()]),
                        )
                        .await?,
                        "optimize_fts_storage",
                        Args::default()
                            .with("progress_cb", progress_cb.clone())
                            .with("vacuum", vacuum.clone()),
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

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.fts_layout_drift`
fn maintenance_admin_fts_layout_drift(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            let mut holder = Val::None;
            let scope_2 = call(
                world,
                "persistence.sqlite.admin._maintenance:translated",
                Args::default(),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                holder = call(
                    world,
                    "persistence.sqlite.admin._maintenance:StoreHolder",
                    Args::new([world.get(&this, "db_path").await?])
                        .with("read_only", Val::Bool(true)),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            let done_4 = block(async {
                let conn = world.get(&holder, "_conn").await?;
                return Ok(Flow::Return(if conn.is_none() {
                    list(vec![])
                } else {
                    call(
                        world,
                        "persistence.sqlite.admin._maintenance:fts_layout_drift",
                        Args::new([world.call(&conn, "cursor", Args::default()).await?]),
                    )
                    .await?
                }));
            })
            .await;
            block(async {
                world.call(&holder, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            match done_4? {
                flow @ Flow::Return(_) => return Ok(flow),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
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

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.fts_storage_notice`
fn maintenance_admin_fts_storage_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut drift = Val::None;
        let mut legacy_inline = Val::None;
        let mut interrupted = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = call(world, "persistence.sqlite.admin._maintenance:StoreHolder", Args::new([world.get(&this, "db_path").await?]).with("read_only", Val::Bool(true))).await?;
let done_3 = block(async {
let conn = world.get(&holder, "_conn").await?;
if conn.is_none() {
return Err(raised(world, &call(world, "sqlite3:ProgrammingError", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SessionDB for ");
shown_4 += &shown(world, &world.get(&holder, "db_path").await?, ' ', "").await?;
shown_4.push_str(" is closed");
Val::from(shown_4) }])).await?).await);
}
let cursor = world.call(&conn, "cursor", Args::default()).await?;
drift = call(world, "persistence.sqlite.admin._maintenance:fts_layout_drift", Args::new([cursor.clone()])).await?;
legacy_inline = call(world, "persistence.sqlite.admin._maintenance:_db_has_legacy_inline_fts", Args::new([cursor.clone()])).await?;
interrupted = call(world, "builtins:bool", Args::new([{ let first_5 = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM state_meta WHERE key = 'fts_rebuild_high_water' LIMIT 1")])).await?, "fetchone", Args::default()).await?;
if world.is_true(&first_5).await? { first_5 } else { world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name LIKE 'fts\\_v22\\_trash\\_%' ESCAPE '\\' LIMIT 1")])).await?, "fetchone", Args::default()).await? } }])).await?;
Ok(Flow::Next)
}).await;
block(async {
world.call(&holder, "close", Args::default()).await?;
Ok(Flow::Next)
}).await?;
done_3?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("drift"), drift.clone());
            new_7.put(text("legacy_inline"), legacy_inline.clone());
            new_7.put(text("interrupted"), interrupted.clone());
            new_7.done()
        })
    })
}

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.schema_drift_reason`
fn maintenance_admin_schema_drift_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.admin._maintenance:_reconcile")
                            .await?,
                        "schema_drift_reason",
                        Args::new([world.get(&this, "db_path").await?]),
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

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.repair_declarative_schema`
fn maintenance_admin_repair_declarative_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let backup = locals.take("backup");
        world
            .call(
                &this,
                "_require_writable",
                Args::new([text("repair_declarative_schema")]),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.admin._maintenance:_reconcile")
                            .await?,
                        "repair_declarative_schema",
                        Args::new([world.get(&this, "db_path").await?])
                            .with("backup", backup.clone()),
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

/// `persistence.sqlite.admin._maintenance:MaintenanceAdmin.reconcile_drift_for_browse`
fn maintenance_admin_reconcile_drift_for_browse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "_require_writable",
                Args::new([text("reconcile_drift_for_browse")]),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.admin._maintenance:_reconcile")
                            .await?,
                        "reconcile_drift_for_browse",
                        Args::new([world.get(&this, "db_path").await?]),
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

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.admin._maintenance:_optimize_fts",
        optimize_fts
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_try_checkpoint",
        try_checkpoint
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_TeardownProgress.info",
        teardown_progress_info
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_VacuumProgress.info",
        vacuum_progress_info
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_HolderWatch.__init__",
        holder_watch_init
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_HolderWatch.held",
        holder_watch_held
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_HolderWatch._refresh",
        holder_watch_refresh
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_HolderWatch._run",
        holder_watch_run
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_HolderWatch.__enter__",
        holder_watch_enter
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_HolderWatch.__exit__",
        holder_watch_exit
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.__init__",
        fts_storage_optimizer_init
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._next_chunk_rows",
        fts_storage_optimizer_next_chunk_rows
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_rebuild_finish",
        fts_storage_optimizer_fts_rebuild_finish
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_rebuild_finish.<locals>._do",
        fts_storage_optimizer_fts_rebuild_finish_do
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.fts_rebuild_step",
        fts_storage_optimizer_fts_rebuild_step
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.fts_rebuild_step.<locals>._do",
        fts_storage_optimizer_fts_rebuild_step_do
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_trash_step",
        fts_storage_optimizer_fts_teardown_trash_step
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_trash_step.<locals>._do",
        fts_storage_optimizer_fts_teardown_trash_step_do
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_trash_step.<locals>._drop",
        fts_storage_optimizer_fts_teardown_trash_step_drop
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_teardown_start_table",
        fts_storage_optimizer_fts_teardown_start_table
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._reseed_missing_progress",
        fts_storage_optimizer_reseed_missing_progress
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._fts_index_known_empty",
        fts_storage_optimizer_fts_index_known_empty
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._reset_fts_index_to_empty",
        fts_storage_optimizer_reset_fts_index_to_empty
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._seed_fts_rebuild_markers",
        fts_storage_optimizer_seed_fts_rebuild_markers
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._repair_optimize_bookkeeping",
        fts_storage_optimizer_repair_optimize_bookkeeping
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._repair_optimize_bookkeeping.<locals>._do",
        fts_storage_optimizer_repair_optimize_bookkeeping_do
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.fts_optimize_available",
        fts_storage_optimizer_fts_optimize_available
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._demote_legacy_fts_to_trash",
        fts_storage_optimizer_demote_legacy_fts_to_trash
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._demote_legacy_fts_to_trash.<locals>._stage",
        fts_storage_optimizer_demote_legacy_fts_to_trash_stage
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._ensure_v23_fts_tables",
        fts_storage_optimizer_ensure_v23_fts_tables
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._optimize_drive",
        fts_storage_optimizer_optimize_drive
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._optimize_vacuum",
        fts_storage_optimizer_optimize_vacuum
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._optimize_vacuum.<locals>._tick",
        fts_storage_optimizer_optimize_vacuum_tick
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer._optimize_settle",
        fts_storage_optimizer_optimize_settle
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.optimize_fts_storage",
        fts_storage_optimizer_optimize_fts_storage
    ),
    code!(
        "persistence.sqlite.admin._maintenance:_FtsStorageOptimizer.optimize_fts_storage.<locals>.<lambda>",
        fts_storage_optimizer_optimize_fts_storage_lambda
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.vacuum",
        maintenance_admin_vacuum
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin._page_pragmas",
        maintenance_admin_page_pragmas
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.logical_size_bytes",
        maintenance_admin_logical_size_bytes
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.freelist_ratio",
        maintenance_admin_freelist_ratio
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.vacuum_blockers",
        maintenance_admin_vacuum_blockers
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.try_acquire_auto_maintenance_lock",
        maintenance_admin_try_acquire_auto_maintenance_lock
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.release_auto_maintenance_lock",
        maintenance_admin_release_auto_maintenance_lock
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.fts_optimize_available",
        maintenance_admin_fts_optimize_available
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.optimize_fts_storage",
        maintenance_admin_optimize_fts_storage
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.fts_layout_drift",
        maintenance_admin_fts_layout_drift
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.fts_storage_notice",
        maintenance_admin_fts_storage_notice
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.schema_drift_reason",
        maintenance_admin_schema_drift_reason
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.repair_declarative_schema",
        maintenance_admin_repair_declarative_schema
    ),
    code!(
        "persistence.sqlite.admin._maintenance:MaintenanceAdmin.reconcile_drift_for_browse",
        maintenance_admin_reconcile_drift_for_browse
    ),
];
