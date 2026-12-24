//! `persistence.sqlite.workers._runtime_workers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.workers._runtime_workers:declare_detached_worker`
fn declare_detached_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let scope = locals.take("scope");
        let admission_id = locals.take("admission_id");
        let socket_path = locals.take("socket_path");
        let record = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    text("pid"),
                    text("birth"),
                    text("execution_id"),
                    text("generation"),
                    text("session_id"),
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                new_1.put(key.clone(), item(world, &scope, &key).await?);
            }
            new_1.done()
        };
        let live_boot_id = world
            .look_up("hermes_cli.process_identity:_live_boot_id")
            .await?;
        world
            .call(
                &record,
                "update",
                Args::default()
                    .with("admission_id", admission_id.clone())
                    .with("socket", socket_path.clone())
                    .with(
                        "boot_id",
                        world
                            .call(&live_boot_id, "__call__", Args::default())
                            .await?,
                    ),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?)"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.workers._runtime_workers:DETACHED_RECORD_PREFIX").await?, &item(world, &scope, &text("execution_id")).await?).await?, call(world, "json:dumps", Args::new([record.clone()])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:_valid_base_record`
fn valid_base_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let prefix = locals.take("prefix");
        let record = locals.take("record");
        let expected_keys = locals.take("expected_keys");
        if !(world
            .is_instance(&record, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([record.clone()])).await?,
                    &set(
                        world,
                        vec![
                            world
                                .look_up("persistence.sqlite.workers._runtime_workers:_STOP_KEY")
                                .await?,
                        ],
                    )
                    .await?,
                )
                .await?,
                &expected_keys,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if (contains(
            world,
            &record,
            &world
                .look_up("persistence.sqlite.workers._runtime_workers:_STOP_KEY")
                .await?,
        )
        .await?)
            && (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(
                        world,
                        &record,
                        &world
                            .look_up("persistence.sqlite.workers._runtime_workers:_STOP_KEY")
                            .await?,
                    )
                    .await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            ))
        {
            return Ok(Val::None);
        }
        if (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([item(world, &record, &text("pid")).await?]),
            )
            .await?,
            &world.name("builtins:int")?,
        )) || (ordered(
            world,
            &item(world, &record, &text("pid")).await?,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?)
            || (!contains(
                world,
                &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &record, &text("birth")).await?]),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "math:isfinite",
                        Args::new([item(world, &record, &text("birth")).await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if (!item(world, &record, &text("boot_id")).await?.is_none())
            && !(world
                .is_instance(
                    &item(world, &record, &text("boot_id")).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([item(world, &record, &text("generation")).await?]),
            )
            .await?,
            &world.name("builtins:int")?,
        )) || !({
            let mut found_1 = true;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([text("session_id"), text("socket"), text("admission_id")]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let field = thing_4;
                if !(world
                    .is_instance(
                        &item(world, &record, &field).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?
                    && world.is_true(&item(world, &record, &field).await?).await?)
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Ok(Val::None);
        }
        let execution_id = op(
            world,
            Op::Add,
            &text("admission-worker:"),
            &item(world, &record, &text("admission_id")).await?,
        )
        .await?;
        if (!equal(
            world,
            &item(world, &record, &text("execution_id")).await?,
            &execution_id,
        )
        .await?)
            || (!equal(
                world,
                &key,
                &op(world, Op::Add, &prefix, &execution_id).await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(execution_id.clone())
    })
}

/// `persistence.sqlite.workers._runtime_workers:_detached_link`
fn detached_link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let record = locals.take("record");
        let execution_id = call(
            world,
            "persistence.sqlite.workers._runtime_workers:_valid_base_record",
            Args::new([
                key.clone(),
                world
                    .look_up("persistence.sqlite.workers._runtime_workers:DETACHED_RECORD_PREFIX")
                    .await?,
                record.clone(),
                world
                    .look_up("persistence.sqlite.workers._runtime_workers:_DETACHED_RECORD_KEYS")
                    .await?,
            ]),
        )
        .await?;
        if execution_id.is_none() {
            return Ok(Val::None);
        }
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT a.owner_epoch, a.target_session_id FROM session_admissions a JOIN worker_executions w ON w.execution_id=? AND w.generation=a.generation AND w.owner_epoch=a.owner_epoch JOIN sessions s ON s.id=w.session_id AND s.runtime_generation=w.generation JOIN sessions logical ON logical.id=a.target_session_id AND logical.runtime_generation=a.generation WHERE a.admission_id=? AND a.generation=? AND a.status='started' AND w.kind='compute' AND w.status IN ('registered','running','terminal') AND w.session_id=json_extract(a.lineage_json,'$[#-1]') AND EXISTS (SELECT 1 FROM json_each(a.lineage_json) WHERE value=?)"), Val::tuple([execution_id.clone(), item(world, &record, &text("admission_id")).await?, item(world, &record, &text("generation")).await?, item(world, &record, &text("session_id")).await?])])).await?, "fetchone", Args::default()).await
    })
}

/// `persistence.sqlite.workers._runtime_workers:_detached_hold_link`
fn detached_hold_link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let record = locals.take("record");
        let execution_id = call(
            world,
            "persistence.sqlite.workers._runtime_workers:_valid_base_record",
            Args::new([
                key.clone(),
                world
                    .look_up("persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX")
                    .await?,
                record.clone(),
                world
                    .look_up("persistence.sqlite.workers._runtime_workers:_DETACHED_HOLD_KEYS")
                    .await?,
            ]),
        )
        .await?;
        if execution_id.is_none() {
            return Ok(Val::None);
        }
        if !(world
            .is_instance(
                &item(world, &record, &text("target_session_id")).await?,
                &world.name("builtins:str")?,
            )
            .await?)
            || !(world
                .is_true(&item(world, &record, &text("target_session_id")).await?)
                .await?)
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &Val::tuple([text("first_detected_at"), text("check_deadline_at")]),
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let k = thing_4;
                    if (!contains(
                        world,
                        &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                        &call(
                            world,
                            "builtins:type",
                            Args::new([item(world, &record, &k).await?]),
                        )
                        .await?,
                    )
                    .await?)
                        || !(world
                            .is_true(
                                &call(
                                    world,
                                    "math:isfinite",
                                    Args::new([item(world, &record, &k).await?]),
                                )
                                .await?,
                            )
                            .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Ok(Val::None);
        }
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT a.owner_epoch, w.status FROM session_admissions a JOIN worker_executions w ON w.execution_id=? AND w.generation=a.generation AND w.owner_epoch=a.owner_epoch JOIN sessions s ON s.id=w.session_id AND s.runtime_generation=w.generation JOIN sessions logical ON logical.id=a.target_session_id AND logical.runtime_generation=a.generation WHERE a.admission_id=? AND a.target_session_id=? AND a.generation=? AND a.status='unknown' AND w.kind='compute' AND w.status IN ('unknown','terminal') AND w.session_id=json_extract(a.lineage_json,'$[#-1]') AND EXISTS (SELECT 1 FROM json_each(a.lineage_json) WHERE value=?)"), Val::tuple([execution_id.clone(), item(world, &record, &text("admission_id")).await?, item(world, &record, &text("target_session_id")).await?, item(world, &record, &text("generation")).await?, item(world, &record, &text("session_id")).await?])])).await?, "fetchone", Args::default()).await
    })
}

/// `persistence.sqlite.workers._runtime_workers:_detached_worker_liveness`
fn detached_worker_liveness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let psutil = world.look_up("psutil").await?;
        let live_boot_id = world
            .look_up("hermes_cli.process_identity:_live_boot_id")
            .await?;
        let worker_birth = world
            .look_up("hermes_cli.process_identity:worker_birth")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &record, &text("pid")).await?,
                item(world, &record, &text("birth")).await?,
            ]),
        )
        .await?;
        let pid = part_1;
        let birth = part_2;
        if (!equal(world, &world.look_up("os:name").await?, &text("posix")).await?)
            || (equal(
                world,
                &pid,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?)
        {
            return Ok(text("dead"));
        }
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                item(world, &record, &text("boot_id")).await?,
                world
                    .call(&live_boot_id, "__call__", Args::default())
                    .await?,
            ]),
        )
        .await?;
        let recorded = part_3;
        let current = part_4;
        if world.is_true(&recorded).await?
            && world.is_true(&current).await?
            && (!equal(world, &recorded, &current).await?)
        {
            return Ok(text("dead"));
        }
        let boot_proven = {
            let first_5 = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_6 = recorded.clone();
                    if world.is_true(&first_6).await? {
                        current.clone()
                    } else {
                        first_6
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::Bool(
                    !(world
                        .is_true(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([psutil.clone(), text("LINUX"), Val::Bool(false)]),
                            )
                            .await?,
                        )
                        .await?),
                )
            }
        };
        let mut proc = Val::None;
        let mut real_uid = Val::None;
        let mut live_birth = Val::None;
        let mut status = Val::None;
        let mut running = Val::None;
        let mut each_7 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(2)])).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let _unused = thing_8;
            let mut done_9 = block(async {
                proc = world
                    .call(&psutil, "Process", Args::new([pid.clone()]))
                    .await?;
                real_uid = world
                    .get(&world.call(&proc, "uids", Args::default()).await?, "real")
                    .await?;
                live_birth = world
                    .call(&worker_birth, "__call__", Args::new([proc.clone()]))
                    .await?;
                status = world.call(&proc, "status", Args::default()).await?;
                running = world.call(&proc, "is_running", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(
                    world,
                    &error_10,
                    &world.get(&psutil, "NoSuchProcess").await?,
                )
                .await?
                {
                    done_9 = block(async {
                        return Ok(Flow::Return(text("dead")));
                    })
                    .await;
                } else if takes(
                    world,
                    &error_10,
                    &Val::tuple([
                        world.get(&psutil, "Error").await?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_9 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Return(value) => return Ok(value),
                Flow::Continue => continue,
                Flow::Next | Flow::Break => {}
            }
            if (equal(world, &status, &world.get(&psutil, "STATUS_ZOMBIE").await?).await?)
                || !world.is_true(&running).await?
            {
                return Ok(text("dead"));
            }
            if (!equal(
                world,
                &real_uid,
                &call(world, "os:getuid", Args::default()).await?,
            )
            .await?)
                || (!equal(world, &live_birth, &birth).await?)
            {
                return Ok(text("dead"));
            }
            return Ok(if world.is_true(&boot_proven).await? {
                text("alive")
            } else {
                text("unverified")
            });
        }
        Ok(text("unverified"))
    })
}

/// `persistence.sqlite.workers._runtime_workers:_meta_records`
fn meta_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let prefix = locals.take("prefix");
        let linker = locals.take("linker");
        let records = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT key,value FROM state_meta WHERE key>=? AND key<?"),
                            Val::tuple([
                                prefix.clone(),
                                op(
                                    world,
                                    Op::Add,
                                    &item(
                                        world,
                                        &prefix,
                                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                                    )
                                    .await?,
                                    &text("/"),
                                )
                                .await?,
                            ]),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        let mut record = Val::None;
        let mut each_1 = Each::of(world, &records).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let raw = part_4;
            let mut done_5 = block(async {
                record = call(world, "json:loads", Args::new([raw.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(
                    world,
                    &error_6,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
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
            done_5?;
            let link = world
                .call(
                    &linker,
                    "__call__",
                    Args::new([conn.clone(), key.clone(), record.clone()]),
                )
                .await?;
            locals
                .give(Val::tuple([key.clone(), record.clone(), link.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:_detached_records`
fn detached_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_meta_records",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.workers._runtime_workers:DETACHED_RECORD_PREFIX")
                    .await?,
                world
                    .look_up("persistence.sqlite.workers._runtime_workers:_detached_link")
                    .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._runtime_workers:_detached_hold_records`
fn detached_hold_records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_meta_records",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX")
                    .await?,
                world
                    .look_up("persistence.sqlite.workers._runtime_workers:_detached_hold_link")
                    .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._runtime_workers:read_detached_reservations`
fn read_detached_reservations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_epoch",
            Args::new([conn.clone(), epoch.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._runtime_workers:_detached_records",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
                    let _unused = part_4;
                    let record = part_5;
                    let link = part_6;
                    if !(!link.is_none()
                        && (equal(world, &item(world, &link, &Val::Int(0)).await?, &epoch).await?))
                    {
                        continue;
                    }
                    all_1.push(
                        call(
                            world,
                            "persistence.sqlite.workers._runtime_workers:_public",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._runtime_workers:read_detached_holds`
fn read_detached_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_epoch",
            Args::new([conn.clone(), epoch.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._runtime_workers:_detached_hold_records",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
                    let _unused = part_4;
                    let record = part_5;
                    let link = part_6;
                    if !!link.is_none() {
                        continue;
                    }
                    all_1.push(
                        call(
                            world,
                            "persistence.sqlite.workers._runtime_workers:_public",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._runtime_workers:detached_hold_for_admission`
fn detached_hold_for_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let key = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX")
                    .await?,
                &text("admission-worker:"),
            )
            .await?,
            &call(world, "builtins:str", Args::new([admission_id.clone()])).await?,
        )
        .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        let mut record = Val::None;
        let mut done_1 = block(async {
            record = call(
                world,
                "json:loads",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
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
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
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
        Ok(
            if !call(
                world,
                "persistence.sqlite.workers._runtime_workers:_detached_hold_link",
                Args::new([conn.clone(), key.clone(), record.clone()]),
            )
            .await?
            .is_none()
            {
                call(
                    world,
                    "persistence.sqlite.workers._runtime_workers:_public",
                    Args::new([record.clone()]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.workers._runtime_workers:_held_root_execution_ids`
fn held_root_execution_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT key FROM state_meta WHERE key>=? AND key<?"), Val::tuple([world.look_up("persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX").await?, op(world, Op::Add, &item(world, &world.look_up("persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX").await?, &slice(world, Val::None, Val::Int(-1), Val::None).await?).await?, &text("/")).await?])])).await?, "fetchall", Args::default()).await?;
        call(world, "builtins:frozenset", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &rows).await?;
while let Some(thing_3) = each_2.next(world).await? {
let [part_4] = unpack(world, &thing_3).await?;
let key = part_4;
all_1.push(item(world, &key, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX").await?])).await?, Val::None, Val::None).await?).await?);
}
all_1 })])).await
    })
}

/// `persistence.sqlite.workers._runtime_workers:_public`
fn public(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&record, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!equal(world, &key, &text("boot_id")).await?) {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._runtime_workers:_move_execution`
fn move_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let epoch = locals.take("epoch");
        let old_epoch = locals.take("old_epoch");
        let status = locals.take("status");
        let head = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM session_admissions WHERE admission_id=? AND status=? AND owner_epoch=?"), Val::tuple([admission_id.clone(), status.clone(), old_epoch.clone()])])).await?, "fetchone", Args::default()).await?;
        if head.is_none() {
            return Ok(Val::Bool(false));
        }
        let members = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._runtime_workers:_execution_rows",
                    Args::new([conn.clone(), head.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let member = thing_3;
                if !(equal(
                    world,
                    &item(world, &member, &text("status")).await?,
                    &status,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(member.clone());
            }
            all_1
        });
        let moved = call(world, "builtins:sum", Args::new([list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &members).await?;
while let Some(thing_6) = each_5.next(world).await? {
let member = thing_6;
all_4.push(world.get(&world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET status='started',owner_epoch=? WHERE admission_id=? AND status=? AND owner_epoch=?"), Val::tuple([epoch.clone(), item(world, &member, &text("admission_id")).await?, status.clone(), old_epoch.clone()])])).await?, "rowcount").await?);
}
all_4 })])).await?;
        Ok(Val::Bool(
            equal(
                world,
                &moved,
                &call(world, "builtins:len", Args::new([members.clone()])).await?,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.workers._runtime_workers:_promote_hold_to_reservation`
fn promote_hold_to_reservation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let key = locals.take("key");
        let record = locals.take("record");
        let old_epoch = locals.take("old_epoch");
        let worker_status = locals.take("worker_status");
        let new_worker_status = if equal(world, &worker_status, &text("terminal")).await? {
            text("terminal")
        } else {
            text("running")
        };
        let moved_worker = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE worker_executions SET owner_epoch=?,status=? WHERE execution_id=? AND owner_epoch=?"), Val::tuple([epoch.clone(), new_worker_status.clone(), item(world, &record, &text("execution_id")).await?, old_epoch.clone()])])).await?, "rowcount").await?;
        if (!equal(world, &moved_worker, &Val::Int(1)).await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.workers._runtime_workers:_move_execution",
                        Args::new([
                            conn.clone(),
                            item(world, &record, &text("admission_id")).await?,
                            epoch.clone(),
                            old_epoch.clone(),
                            text("unknown"),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._runtime_workers:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("UPDATE worker_executions SET owner_epoch=?,status=CASE WHEN status='unknown' THEN 'running' ELSE status END WHERE execution_id>=? AND execution_id<? AND kind='child' AND owner_epoch=?"), Val::tuple({ let mut all_1 = Vec::new();
all_1.push(epoch.clone());
all_1.extend(world.items(&call(world, "persistence.sqlite.workers._runtime_workers:descendant_range", Args::new([item(world, &record, &text("execution_id")).await?])).await?).await?);
all_1.push(old_epoch.clone());
all_1 })])).await?;
        let stored = {
            let new_2 = NewDict::default();
            let mut each_3 = Each::of(
                world,
                &op(
                    world,
                    Op::Or,
                    &world
                        .look_up(
                            "persistence.sqlite.workers._runtime_workers:_DETACHED_RECORD_KEYS",
                        )
                        .await?,
                    &set(
                        world,
                        vec![
                            world
                                .look_up("persistence.sqlite.workers._runtime_workers:_STOP_KEY")
                                .await?,
                        ],
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let key_2 = thing_4;
                if !(contains(world, &record, &key_2).await?) {
                    continue;
                }
                new_2.put(key_2.clone(), item(world, &record, &key_2).await?);
            }
            new_2.done()
        };
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.workers._runtime_workers:DETACHED_RECORD_PREFIX").await?, &item(world, &record, &text("execution_id")).await?).await?, call(world, "json:dumps", Args::new([stored.clone()])).await?])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM state_meta WHERE key=?"),
                    Val::tuple([key.clone()]),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                    Val::tuple([item(world, &record, &text("target_session_id")).await?]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_public",
            Args::new([stored.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._runtime_workers:_hold_reservation`
fn hold_reservation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let record = locals.take("record");
        let target_session_id = locals.take("target_session_id");
        let now = locals.take("now");
        let stop_generation = locals.take("stop_generation");
        let hold = call(world, "builtins:dict", Args::new([record.clone()]).with("target_session_id", target_session_id.clone()).with("first_detected_at", now.clone()).with("check_deadline_at", op(world, Op::Add, &now, &world.look_up("persistence.sqlite.workers._runtime_workers:UNVERIFIED_CHECK_WINDOW_S").await?).await?)).await?;
        if (is_same(
            &call(world, "builtins:type", Args::new([stop_generation.clone()])).await?,
            &world.name("builtins:int")?,
        )) && (equal(
            world,
            &stop_generation,
            &item(world, &record, &text("generation")).await?,
        )
        .await?)
        {
            let new_1 = stop_generation.clone();
            put_item(
                world,
                &hold,
                &world
                    .look_up("persistence.sqlite.workers._runtime_workers:_STOP_KEY")
                    .await?,
                new_1,
            )
            .await?;
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX").await?, &item(world, &record, &text("execution_id")).await?).await?, call(world, "json:dumps", Args::new([hold.clone()])).await?])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM state_meta WHERE key=?"),
                    Val::tuple([key.clone()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:hold_unverified_loss`
fn hold_unverified_loss(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let require_exit = locals.take("require_exit");
        let stop_generation = locals.take("stop_generation");
        let key = op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.workers._runtime_workers:DETACHED_RECORD_PREFIX")
                .await?,
            &execution_id,
        )
        .await?;
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if saved.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut record = Val::None;
        let mut done_1 = block(async {
            record = call(
                world,
                "json:loads",
                Args::new([item(world, &saved, &Val::Int(0)).await?]),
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
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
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
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let link = call(
            world,
            "persistence.sqlite.workers._runtime_workers:_detached_link",
            Args::new([conn.clone(), key.clone(), record.clone()]),
        )
        .await?;
        if link.is_none() {
            return Ok(Val::Bool(false));
        }
        let verdict = call(
            world,
            "persistence.sqlite.workers._runtime_workers:_detached_worker_liveness",
            Args::new([record.clone()]),
        )
        .await?;
        if (equal(world, &verdict, &text("dead")).await?)
            || ((equal(world, &verdict, &text("alive")).await?)
                && !world.is_true(&require_exit).await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_hold_reservation",
            Args::new([
                conn.clone(),
                key.clone(),
                record.clone(),
                item(world, &link, &Val::Int(1)).await?,
                call(world, "time:time", Args::default()).await?,
                stop_generation.clone(),
            ]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE worker_executions SET status='unknown' WHERE status IN ('registered','running') AND (execution_id=? OR (execution_id>=? AND execution_id<?))"), Val::tuple({ let mut all_3 = Vec::new();
all_3.push(execution_id.clone());
all_3.extend(world.items(&call(world, "persistence.sqlite.workers._runtime_workers:descendant_range", Args::new([execution_id.clone()])).await?).await?);
all_3 })])).await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.workers._runtime_workers:record_hold_stop`
fn record_hold_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let execution_id = locals.take("execution_id");
        let generation = locals.shared("generation");
        let key = Shared::of(
            op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX")
                    .await?,
                &call(world, "builtins:str", Args::new([execution_id.clone()])).await?,
            )
            .await?,
        );
        let write = world.closure(
            "persistence.sqlite.workers._runtime_workers:record_hold_stop.<locals>.write",
            &[],
            record_hold_stop_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("epoch", &epoch),
                ("generation", &generation),
                ("key", &key),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.workers._runtime_workers:record_hold_stop.<locals>.write`
fn record_hold_stop_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let generation = locals.shared("generation");
        let key = locals.shared("key");
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let mut record = Val::None;
        let mut done_1 = block(async {
            record = if !row.is_none() {
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                NewDict::default().done()
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    record = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let link = call(
            world,
            "persistence.sqlite.workers._runtime_workers:_detached_hold_link",
            Args::new([conn.clone(), key.get(), record.clone()]),
        )
        .await?;
        if link.is_none()
            || (!equal(
                world,
                &item(world, &link, &Val::Int(0)).await?,
                &epoch.get(),
            )
            .await?)
            || (!is_same(
                &call(world, "builtins:type", Args::new([generation.get()])).await?,
                &world.name("builtins:int")?,
            ))
            || (!equal(
                world,
                &item(world, &record, &text("generation")).await?,
                &generation.get(),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !equal(
            world,
            &world
                .call(
                    &record,
                    "get",
                    Args::new([world
                        .look_up("persistence.sqlite.workers._runtime_workers:_STOP_KEY")
                        .await?]),
                )
                .await?,
            &generation.get(),
        )
        .await?
        {
            let new_3 = generation.get();
            put_item(
                world,
                &record,
                &world
                    .look_up("persistence.sqlite.workers._runtime_workers:_STOP_KEY")
                    .await?,
                new_3,
            )
            .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE state_meta SET value=? WHERE key=?"),
                        Val::tuple([
                            call(world, "json:dumps", Args::new([record.clone()])).await?,
                            key.get(),
                        ]),
                    ]),
                )
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.workers._runtime_workers:transfer_detached_workers`
fn transfer_detached_workers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let mut key = Val::None;
        let mut record = Val::None;
        let mut link = Val::None;
        let mut verdict = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([call(
                    world,
                    "persistence.sqlite.workers._runtime_workers:_detached_hold_records",
                    Args::new([conn.clone()]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            key = part_3;
            record = part_4;
            link = part_5;
            if link.is_none() {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?;
                continue;
            }
            verdict = call(
                world,
                "persistence.sqlite.workers._runtime_workers:_detached_worker_liveness",
                Args::new([record.clone()]),
            )
            .await?;
            if equal(world, &verdict, &text("dead")).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?;
            } else if equal(world, &verdict, &text("alive")).await? {
                call(
                    world,
                    "persistence.sqlite.workers._runtime_workers:_promote_hold_to_reservation",
                    Args::new([
                        conn.clone(),
                        epoch.clone(),
                        key.clone(),
                        record.clone(),
                        item(world, &link, &Val::Int(0)).await?,
                        item(world, &link, &Val::Int(1)).await?,
                    ]),
                )
                .await?;
            }
        }
        let now = call(world, "time:time", Args::default()).await?;
        let mut each_6 = Each::of(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([call(
                    world,
                    "persistence.sqlite.workers._runtime_workers:_detached_records",
                    Args::new([conn.clone()]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9, part_10] = unpack(world, &thing_7).await?;
            key = part_8;
            record = part_9;
            link = part_10;
            if !link.is_none()
                && (equal(world, &item(world, &link, &Val::Int(0)).await?, &epoch).await?)
            {
                continue;
            }
            if link.is_none()
                || !('compare: {
                    let side_13 = Val::Int(0);
                    let side_11 = item(world, &link, &Val::Int(0)).await?;
                    if !(ordered(world, &side_13, &side_11, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    let side_12 = epoch.clone();
                    if !(ordered(world, &side_11, &side_12, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    true
                })
            {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?;
                continue;
            }
            verdict = call(
                world,
                "persistence.sqlite.workers._runtime_workers:_detached_worker_liveness",
                Args::new([record.clone()]),
            )
            .await?;
            if equal(world, &verdict, &text("dead")).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM state_meta WHERE key=?"),
                            Val::tuple([key.clone()]),
                        ]),
                    )
                    .await?;
                continue;
            }
            if equal(world, &verdict, &text("unverified")).await? {
                call(
                    world,
                    "persistence.sqlite.workers._runtime_workers:_hold_reservation",
                    Args::new([
                        conn.clone(),
                        key.clone(),
                        record.clone(),
                        item(world, &link, &Val::Int(1)).await?,
                        now.clone(),
                    ]),
                )
                .await?;
                continue;
            }
            let moved_worker = world.get(&world.call(&conn, "execute", Args::new([text("UPDATE worker_executions SET owner_epoch=? WHERE execution_id=?"), Val::tuple([epoch.clone(), item(world, &record, &text("execution_id")).await?])])).await?, "rowcount").await?;
            if (!equal(world, &moved_worker, &Val::Int(1)).await?)
                || !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.workers._runtime_workers:_move_execution",
                            Args::new([
                                conn.clone(),
                                item(world, &record, &text("admission_id")).await?,
                                epoch.clone(),
                                item(world, &link, &Val::Int(0)).await?,
                                text("started"),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._runtime_workers:AuthorityRefusal",
                        Args::new([text("stale_generation")]),
                    )
                    .await?,
                )
                .await);
            }
            world.call(&conn, "execute", Args::new([text("UPDATE worker_executions SET owner_epoch=? WHERE execution_id>=? AND execution_id<? AND kind='child' AND owner_epoch=?"), Val::tuple({ let mut all_14 = Vec::new();
all_14.push(epoch.clone());
all_14.extend(world.items(&call(world, "persistence.sqlite.workers._runtime_workers:descendant_range", Args::new([item(world, &record, &text("execution_id")).await?])).await?).await?);
all_14.push(item(world, &link, &Val::Int(0)).await?);
all_14 })])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:recheck_detached_hold`
fn recheck_detached_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let execution_id = locals.take("execution_id");
        let key = Shared::of(
            op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX")
                    .await?,
                &call(world, "builtins:str", Args::new([execution_id.clone()])).await?,
            )
            .await?,
        );
        let mut record = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            call(
                world,
                "persistence.sqlite.workers._runtime_workers:_epoch",
                Args::new([conn.clone(), epoch.get()]),
            )
            .await?;
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key=?"),
                                Val::tuple([key.get()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if row.is_none() {
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.workers._runtime_workers:DetachedHoldVerdict",
                        Args::default().with("status", text("missing")),
                    )
                    .await?,
                ));
            }
            let mut done_4 = block(async {
                record = call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
                    ]),
                )
                .await?
                {
                    done_4 = block(async {
                        record = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_4?;
            if record.is_none()
                || (call(
                    world,
                    "persistence.sqlite.workers._runtime_workers:_detached_hold_link",
                    Args::new([conn.clone(), key.get(), record.clone()]),
                )
                .await?
                .is_none())
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.workers._runtime_workers:DetachedHoldVerdict",
                        Args::default().with("status", text("missing")),
                    )
                    .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let verdict = Shared::of(
            call(
                world,
                "persistence.sqlite.workers._runtime_workers:_detached_worker_liveness",
                Args::new([record.clone()]),
            )
            .await?,
        );
        let now = Shared::of(call(world, "time:time", Args::default()).await?);
        let write = world.closure(
            "persistence.sqlite.workers._runtime_workers:recheck_detached_hold.<locals>.write",
            &[],
            recheck_detached_hold_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("epoch", &epoch),
                ("key", &key),
                ("now", &now),
                ("verdict", &verdict),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.workers._runtime_workers:recheck_detached_hold.<locals>.write`
fn recheck_detached_hold_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.shared("epoch");
        let key = locals.shared("key");
        let now = locals.shared("now");
        let verdict = locals.shared("verdict");
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let current = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([key.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if current.is_none() {
            return call(
                world,
                "persistence.sqlite.workers._runtime_workers:DetachedHoldVerdict",
                Args::default().with("status", text("missing")),
            )
            .await;
        }
        let mut live_record = Val::None;
        let mut done_1 = block(async {
            live_record = call(
                world,
                "json:loads",
                Args::new([item(world, &current, &Val::Int(0)).await?]),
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
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    live_record = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let link = if live_record.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.workers._runtime_workers:_detached_hold_link",
                Args::new([conn.clone(), key.get(), live_record.clone()]),
            )
            .await?
        };
        if live_record.is_none() || link.is_none() {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM state_meta WHERE key=?"),
                        Val::tuple([key.get()]),
                    ]),
                )
                .await?;
            return call(
                world,
                "persistence.sqlite.workers._runtime_workers:DetachedHoldVerdict",
                Args::default().with("status", text("missing")),
            )
            .await;
        }
        if equal(world, &verdict.get(), &text("dead")).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM state_meta WHERE key=?"),
                        Val::tuple([key.get()]),
                    ]),
                )
                .await?;
            return call(
                world,
                "persistence.sqlite.workers._runtime_workers:DetachedHoldVerdict",
                Args::default().with("status", text("dead")),
            )
            .await;
        }
        if equal(world, &verdict.get(), &text("alive")).await? {
            let reservation = call(
                world,
                "persistence.sqlite.workers._runtime_workers:_promote_hold_to_reservation",
                Args::new([
                    conn.clone(),
                    epoch.get(),
                    key.get(),
                    live_record.clone(),
                    item(world, &link, &Val::Int(0)).await?,
                    item(world, &link, &Val::Int(1)).await?,
                ]),
            )
            .await?;
            return call(
                world,
                "persistence.sqlite.workers._runtime_workers:DetachedHoldVerdict",
                Args::default()
                    .with("status", text("alive"))
                    .with("reservation", reservation.clone()),
            )
            .await;
        }
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:DetachedHoldVerdict",
            Args::default().with("status", text("unverified")).with(
                "check_window_expired",
                Val::Bool(
                    ordered(
                        world,
                        &now.get(),
                        &call(
                            world,
                            "builtins:float",
                            Args::new([
                                item(world, &live_record, &text("check_deadline_at")).await?
                            ]),
                        )
                        .await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?,
                ),
            ),
        )
        .await
    })
}

/// `persistence.sqlite.workers._runtime_workers:runtime_lineage`
fn runtime_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let local_physical_target = world
            .look_up("persistence.sqlite.authority._local:local_physical_target")
            .await?;
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let chain_cap = world
            .look_up("persistence.sqlite.conversation._store.compression:_CHAIN_CAP")
            .await?;
        let expand_compression_lineage_ids = world
            .look_up(
                "persistence.sqlite.conversation._store.sessions:_expand_compression_lineage_ids",
            )
            .await?;
        let targets = set(
            world,
            vec![
                session_id.clone(),
                world
                    .call(
                        &local_physical_target,
                        "__call__",
                        Args::new([conn.clone(), session_id.clone()]),
                    )
                    .await?,
            ],
        )
        .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT chat_id FROM sessions WHERE id=?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if world.is_true(&row).await?
            && world
                .is_true(&item(world, &row, &text("chat_id")).await?)
                .await?
        {
            let saved = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT value FROM state_meta WHERE key=?"),
                                Val::tuple([op(
                                    world,
                                    Op::Add,
                                    &policy_prefix,
                                    &item(world, &row, &text("chat_id")).await?,
                                )
                                .await?]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if !saved.is_none()
                && (contains(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "json:loads",
                                Args::new([item(world, &saved, &Val::Int(0)).await?]),
                            )
                            .await?,
                            "get",
                            Args::new([
                                text("lineage"),
                                list(vec![item(world, &row, &text("chat_id")).await?]),
                            ]),
                        )
                        .await?,
                    &session_id,
                )
                .await?)
            {
                world
                    .call(
                        &targets,
                        "update",
                        Args::new([set(
                            world,
                            vec![
                                item(world, &row, &text("chat_id")).await?,
                                world
                                    .call(
                                        &local_physical_target,
                                        "__call__",
                                        Args::new([
                                            conn.clone(),
                                            item(world, &row, &text("chat_id")).await?,
                                        ]),
                                    )
                                    .await?,
                            ],
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        let mut frontier = call(world, "builtins:list", Args::new([targets.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([chain_cap.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            frontier = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &expand_compression_lineage_ids,
                            "__call__",
                            Args::new([conn.clone(), frontier.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let sid = thing_5;
                    if !(!contains(world, &targets, &sid).await?) {
                        continue;
                    }
                    all_3.push(sid.clone());
                }
                all_3
            });
            if !world.is_true(&frontier).await? {
                return Ok(targets.clone());
            }
            world
                .call(&targets, "update", Args::new([frontier.clone()]))
                .await?;
        }
        return Err(raised(
            world,
            &call(
                world,
                "persistence.sqlite.workers._runtime_workers:AuthorityRefusal",
                Args::new([text("storage_unavailable")]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.workers._runtime_workers:worker_states`
fn worker_states(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT DISTINCT status FROM worker_executions WHERE session_id IN (SELECT value FROM json_each(?)) AND status IN ('registered','running','unknown')"), Val::tuple([call(world, "json:dumps", Args::new([call(world, "builtins:sorted", Args::new([call(world, "persistence.sqlite.workers._runtime_workers:runtime_lineage", Args::new([conn.clone(), session_id.clone()])).await?])).await?])).await?])])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &row, &Val::Int(0)).await?);
}
all_1 }).await
    })
}

/// `persistence.sqlite.workers._runtime_workers:discard_orphan_workers_on_reset`
fn discard_orphan_workers_on_reset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let mut execution_id = Val::None;
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sid = thing_2;
            let orphans = world.call(&world.call(&conn, "execute", Args::new([text("SELECT execution_id FROM worker_executions WHERE session_id=? AND status='unknown' AND execution_id NOT LIKE 'admission-worker:%'"), Val::tuple([sid.clone()])])).await?, "fetchall", Args::default()).await?;
            let mut each_3 = Each::of(world, &orphans).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5] = unpack(world, &thing_4).await?;
                execution_id = part_5;
                world.call(&conn, "execute", Args::new([text("UPDATE worker_executions SET status='terminal' WHERE execution_id=?"), Val::tuple([execution_id.clone()])])).await?;
                call(
                    world,
                    "persistence.sqlite.workers._runtime_workers:compact_terminal_receipts",
                    Args::new([conn.clone(), execution_id.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:retire_child_executions`
fn retire_child_executions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        call(world, "persistence.sqlite.workers._runtime_workers:_retire_children", Args::new([conn.clone(), world.call(&world.call(&conn, "execute", Args::new([text("SELECT execution_id,session_id FROM worker_executions WHERE execution_id>=? AND execution_id<? AND status!='terminal'"), call(world, "persistence.sqlite.workers._runtime_workers:descendant_range", Args::new([execution_id.clone()])).await?])).await?, "fetchall", Args::default()).await?])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:descendant_range`
fn descendant_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        Ok(Val::tuple([
            op(
                world,
                Op::Add,
                &execution_id,
                &world
                    .look_up("persistence.sqlite.workers._runtime_workers:CHILD_SEPARATOR")
                    .await?,
            )
            .await?,
            op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &execution_id,
                    &item(
                        world,
                        &world
                            .look_up("persistence.sqlite.workers._runtime_workers:CHILD_SEPARATOR")
                            .await?,
                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                    )
                    .await?,
                )
                .await?,
                &text(";"),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.workers._runtime_workers:retire_stale_children`
fn retire_stale_children(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let epoch = locals.take("epoch");
        let held_prefixes = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._runtime_workers:_held_root_execution_ids",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let root = thing_3;
                    all_1.push(
                        op(
                            world,
                            Op::Add,
                            &root,
                            &world
                                .look_up(
                                    "persistence.sqlite.workers._runtime_workers:CHILD_SEPARATOR",
                                )
                                .await?,
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await?;
        let mut rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT execution_id,session_id FROM worker_executions WHERE kind='child' AND status!='terminal' AND owner_epoch!=?"), Val::tuple([epoch.clone()])])).await?, "fetchall", Args::default()).await?;
        if world.is_true(&held_prefixes).await? {
            rows = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &rows).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let row = thing_6;
                    if !(!(world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &row, &Val::Int(0)).await?,
                                    "startswith",
                                    Args::new([held_prefixes.clone()]),
                                )
                                .await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_4.push(row.clone());
                }
                all_4
            });
        }
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_retire_children",
            Args::new([conn.clone(), rows.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:_retire_children`
fn retire_children(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let rows = locals.take("rows");
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let child = part_3;
            let _session_id = part_4;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE worker_executions SET status='terminal' WHERE execution_id=?"),
                        Val::tuple([child.clone()]),
                    ]),
                )
                .await?;
            call(
                world,
                "persistence.sqlite.workers._runtime_workers:_compact",
                Args::new([conn.clone(), child.clone()]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.workers._runtime_workers:_end_child_row",
                Args::new([conn.clone(), child.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:_end_child_row`
fn end_child_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let time = world.look_up("time").await?;
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET ended_at=?,end_reason='agent_close' WHERE ended_at IS NULL AND id=(SELECT session_id FROM worker_executions WHERE execution_id=?)"), Val::tuple([world.call(&time, "time", Args::default()).await?, execution_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:clear_detached_reservation`
fn clear_detached_reservation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        world.call(&conn, "execute", Args::new([text("DELETE FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.workers._runtime_workers:DETACHED_RECORD_PREFIX").await?, &execution_id).await?])])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM state_meta WHERE key=?"),
                    Val::tuple([op(
                        world,
                        Op::Add,
                        &world
                            .look_up(
                                "persistence.sqlite.workers._runtime_workers:DETACHED_HOLD_PREFIX",
                            )
                            .await?,
                        &execution_id,
                    )
                    .await?]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:compact_terminal_receipts`
fn compact_terminal_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let keep_detached_reservation = locals.take("keep_detached_reservation");
        if !world.is_true(&keep_detached_reservation).await? {
            call(
                world,
                "persistence.sqlite.workers._runtime_workers:clear_detached_reservation",
                Args::new([conn.clone(), execution_id.clone()]),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:retire_child_executions",
            Args::new([conn.clone(), execution_id.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.workers._runtime_workers:_compact",
            Args::new([conn.clone(), execution_id.clone()]),
        )
        .await?;
        if contains(
            world,
            &execution_id,
            &world
                .look_up("persistence.sqlite.workers._runtime_workers:CHILD_SEPARATOR")
                .await?,
        )
        .await?
        {
            call(
                world,
                "persistence.sqlite.workers._runtime_workers:_end_child_row",
                Args::new([conn.clone(), execution_id.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:_compact`
fn compact(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let drop_annotation_pages = world
            .look_up("persistence.sqlite.workers._receipt:drop_annotation_pages")
            .await?;
        world
            .call(
                &drop_annotation_pages,
                "__call__",
                Args::new([conn.clone(), execution_id.clone()]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("UPDATE worker_receipts SET result_json=? WHERE execution_id=? AND json_valid(result_json) AND (json_type(result_json, '$.messages') IS NOT NULL OR json_type(result_json, '$.session') IS NOT NULL)"), Val::tuple([call(world, "json:dumps", Args::new([world.look_up("persistence.sqlite.workers._runtime_workers:RETIRED_RECEIPT").await?])).await?, execution_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._runtime_workers:retired_receipt`
fn retired_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result_json = locals.take("result_json");
        Ok(Val::Bool(
            equal(
                world,
                &call(world, "json:loads", Args::new([result_json.clone()])).await?,
                &world
                    .look_up("persistence.sqlite.workers._runtime_workers:RETIRED_RECEIPT")
                    .await?,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.workers._runtime_workers:declare_detached_worker",
        declare_detached_worker
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_valid_base_record",
        valid_base_record
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_detached_link",
        detached_link
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_detached_hold_link",
        detached_hold_link
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_detached_worker_liveness",
        detached_worker_liveness
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_meta_records",
        meta_records
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_detached_records",
        detached_records
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_detached_hold_records",
        detached_hold_records
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:read_detached_reservations",
        read_detached_reservations
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:read_detached_holds",
        read_detached_holds
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:detached_hold_for_admission",
        detached_hold_for_admission
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_held_root_execution_ids",
        held_root_execution_ids
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_public",
        public
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_move_execution",
        move_execution
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_promote_hold_to_reservation",
        promote_hold_to_reservation
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_hold_reservation",
        hold_reservation
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:hold_unverified_loss",
        hold_unverified_loss
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:record_hold_stop",
        record_hold_stop
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:record_hold_stop.<locals>.write",
        record_hold_stop_write
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:transfer_detached_workers",
        transfer_detached_workers
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:recheck_detached_hold",
        recheck_detached_hold
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:recheck_detached_hold.<locals>.write",
        recheck_detached_hold_write
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:runtime_lineage",
        runtime_lineage
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:worker_states",
        worker_states
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:discard_orphan_workers_on_reset",
        discard_orphan_workers_on_reset
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:retire_child_executions",
        retire_child_executions
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:descendant_range",
        descendant_range
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:retire_stale_children",
        retire_stale_children
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_retire_children",
        retire_children
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_end_child_row",
        end_child_row
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:clear_detached_reservation",
        clear_detached_reservation
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:compact_terminal_receipts",
        compact_terminal_receipts
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:_compact",
        compact
    ),
    code!(
        "persistence.sqlite.workers._runtime_workers:retired_receipt",
        retired_receipt
    ),
];
