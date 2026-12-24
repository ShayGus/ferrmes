//! `persistence.sqlite.workers._executions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.workers._executions:register_worker_execution`
fn register_worker_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let execution_id = locals.shared("execution_id");
        let session_id = locals.shared("session_id");
        let generation = locals.shared("generation");
        let kind = locals.shared("kind");
        let adoption_secret = locals.take("adoption_secret");
        let require_idle = locals.shared("require_idle");
        let mut each_1 =
            Each::of(world, &Val::tuple([execution_id.get(), session_id.get()])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            call(
                world,
                "persistence.sqlite.workers._executions:_text",
                Args::new([value.clone()]),
            )
            .await?;
        }
        if !contains(
            world,
            &Val::tuple([text("cron"), text("child"), text("compute"), text("kanban")]),
            &kind.get(),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._executions:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let digest = Shared::of(
            call(
                world,
                "persistence.sqlite.workers._executions:_secret_digest",
                Args::new([adoption_secret.clone()]),
            )
            .await?,
        );
        let write = world.closure(
            "persistence.sqlite.workers._executions:register_worker_execution.<locals>.write",
            &[],
            register_worker_execution_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("digest", &digest),
                ("epoch", &epoch),
                ("execution_id", &execution_id),
                ("generation", &generation),
                ("kind", &kind),
                ("require_idle", &require_idle),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.workers._executions:register_worker_execution.<locals>.write`
fn register_worker_execution_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let digest = locals.shared("digest");
        let epoch = locals.shared("epoch");
        let execution_id = locals.shared("execution_id");
        let generation = locals.shared("generation");
        let kind = locals.shared("kind");
        let require_idle = locals.shared("require_idle");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.workers._executions:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let session = call(
            world,
            "persistence.sqlite.workers._executions:_session",
            Args::new([conn.clone(), session_id.get()]),
        )
        .await?;
        if (!is_same(
            &call(world, "builtins:type", Args::new([generation.get()])).await?,
            &world.name("builtins:int")?,
        )) || (!equal(
            world,
            &item(world, &session, &text("runtime_generation")).await?,
            &generation.get(),
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._executions:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        let old = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM worker_executions WHERE execution_id=?"),
                            Val::tuple([execution_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !old.is_none() {
            if !equal(
                world,
                &Val::tuple([
                    item(world, &old, &text("session_id")).await?,
                    item(world, &old, &text("generation")).await?,
                    item(world, &old, &text("kind")).await?,
                    item(world, &old, &text("owner_epoch")).await?,
                    item(world, &old, &text("adoption_digest")).await?,
                ]),
                &Val::tuple([
                    session_id.get(),
                    generation.get(),
                    kind.get(),
                    epoch.get(),
                    digest.get(),
                ]),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._executions:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "persistence.sqlite.workers._executions:_worker_public",
                Args::new([old.clone()]),
            )
            .await;
        }
        let runtime_lineage = world
            .look_up("persistence.sqlite.workers._runtime_workers:runtime_lineage")
            .await?;
        let worker_states = world
            .look_up("persistence.sqlite.workers._runtime_workers:worker_states")
            .await?;
        let targets = world
            .call(
                &runtime_lineage,
                "__call__",
                Args::new([conn.clone(), session_id.get()]),
            )
            .await?;
        if world.is_true(&require_idle.get()).await?
            && {
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &targets).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let sid = thing_4;
                    if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE target_session_id=? AND status IN ('queued','started','unknown')"), Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?).await? {
found_1 = true;
break 'search_2;
}
                }
                found_1
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._executions:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &world
                    .call(
                        &worker_states,
                        "__call__",
                        Args::new([conn.clone(), session_id.get()]),
                    )
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._executions:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        if {
            let mut found_5 = false;
            let mut each_7 = Each::of(world, &targets).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let sid = thing_8;
                if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM session_admissions WHERE target_session_id=? AND status='unknown'"), Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?).await? {
found_5 = true;
break 'search_6;
}
            }
            found_5
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._executions:AuthorityRefusal",
                    Args::new([text("unknown_execution")]),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO worker_executions(execution_id,session_id,kind,owner_epoch,generation,status,adoption_digest)\n            VALUES(?,?,?,?,?,'registered',?)"), Val::tuple([execution_id.get(), session_id.get(), kind.get(), epoch.get(), generation.get(), digest.get()])])).await?;
        call(
            world,
            "persistence.sqlite.workers._executions:_worker_public",
            Args::new([call(
                world,
                "persistence.sqlite.workers._executions:_worker_assignment",
                Args::new([
                    conn.clone(),
                    execution_id.get(),
                    session_id.get(),
                    generation.get(),
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.workers._executions:adopt_worker_execution`
fn adopt_worker_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.shared("epoch");
        let execution_id = locals.shared("execution_id");
        let session_id = locals.shared("session_id");
        let generation = locals.shared("generation");
        let adoption_secret = locals.take("adoption_secret");
        let hmac = Shared::of(world.look_up("hmac").await?);
        let digest = Shared::of(
            call(
                world,
                "persistence.sqlite.workers._executions:_secret_digest",
                Args::new([adoption_secret.clone()]),
            )
            .await?,
        );
        let write = world.closure(
            "persistence.sqlite.workers._executions:adopt_worker_execution.<locals>.write",
            &[],
            adopt_worker_execution_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("digest", &digest),
                ("epoch", &epoch),
                ("execution_id", &execution_id),
                ("generation", &generation),
                ("hmac", &hmac),
                ("session_id", &session_id),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([write.clone()]))
            .await
    })
}

/// `persistence.sqlite.workers._executions:adopt_worker_execution.<locals>.write`
fn adopt_worker_execution_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let digest = locals.shared("digest");
        let epoch = locals.shared("epoch");
        let execution_id = locals.shared("execution_id");
        let generation = locals.shared("generation");
        let hmac = locals.shared("hmac");
        let session_id = locals.shared("session_id");
        call(
            world,
            "persistence.sqlite.workers._executions:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.workers._executions:_worker_assignment",
            Args::new([
                conn.clone(),
                execution_id.get(),
                session_id.get(),
                generation.get(),
            ]),
        )
        .await?;
        if equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("terminal"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._executions:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &hmac.get(),
                        "compare_digest",
                        Args::new([
                            item(world, &row, &text("adoption_digest")).await?,
                            digest.get(),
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
                    "persistence.sqlite.workers._executions:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &world
                    .call(
                        &execution_id.get(),
                        "startswith",
                        Args::new([text("admission-worker:")]),
                    )
                    .await?,
            )
            .await?
            && (!equal(
                world,
                &item(world, &row, &text("owner_epoch")).await?,
                &epoch.get(),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._executions:AuthorityRefusal",
                    Args::new([text("stale_epoch")]),
                )
                .await?,
            )
            .await);
        }
        let mut changed = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.workers._executions:_linked_worker_execution",
                Args::new([
                    conn.clone(),
                    session_id.get(),
                    generation.get(),
                    item(world, &row, &text("owner_epoch")).await?,
                    Val::tuple([text("started"), text("unknown")]),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let linked = thing_2;
            changed = world.call(&conn, "execute", Args::new([text("UPDATE session_admissions SET owner_epoch=?,status='started'\n                WHERE admission_id=? AND generation=? AND owner_epoch=?\n                AND status IN ('started','unknown')"), Val::tuple([epoch.get(), item(world, &linked, &text("admission_id")).await?, generation.get(), item(world, &row, &text("owner_epoch")).await?])])).await?;
            if !equal(world, &world.get(&changed, "rowcount").await?, &Val::Int(1)).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._executions:AuthorityRefusal",
                        Args::new([text("stale_generation")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        changed = world.call(&conn, "execute", Args::new([text("UPDATE worker_executions SET owner_epoch=?,status='running' WHERE execution_id=?"), Val::tuple([epoch.get(), execution_id.get()])])).await?;
        if !equal(world, &world.get(&changed, "rowcount").await?, &Val::Int(1)).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._executions:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.workers._executions:_worker_public",
            Args::new([call(
                world,
                "persistence.sqlite.workers._executions:_worker_assignment",
                Args::new([
                    conn.clone(),
                    execution_id.get(),
                    session_id.get(),
                    generation.get(),
                ]),
            )
            .await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.workers._executions:register_worker_execution",
        register_worker_execution
    ),
    code!(
        "persistence.sqlite.workers._executions:adopt_worker_execution",
        adopt_worker_execution
    ),
];
