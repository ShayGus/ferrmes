//! `persistence.sqlite.services` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.services:probe_state_db`
fn probe_state_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            return call(
                world,
                "persistence.sqlite.services:StorageProbe",
                Args::default()
                    .with("status", text("ok"))
                    .with("detail", text("not initialized")),
            )
            .await;
        }
        if equal(
            world,
            &call(
                world,
                "persistence.sqlite.services:storage_state",
                Args::new([path.clone()]),
            )
            .await?,
            &world
                .look_up("persistence.sqlite.services:STORAGE_CORRUPT")
                .await?,
        )
        .await?
        {
            return call(
                world,
                "persistence.sqlite.services:StorageProbe",
                Args::default().with("status", text("degraded")).with(
                    "detail",
                    world
                        .look_up("persistence.sqlite.services:STORAGE_CORRUPT")
                        .await?,
                ),
            )
            .await;
        }
        let mut done_1 = block(async {
            let connect_tracked = world
                .look_up("hermes_cli.sqlite_safe_read:connect_tracked")
                .await?;
            let read_only_db_uri = world
                .look_up("persistence.sqlite._state.holders:read_only_db_uri")
                .await?;
            let scope_2 = call(
                world,
                "persistence.sqlite.services:closing",
                Args::new([world
                    .call(
                        &connect_tracked,
                        "__call__",
                        Args::new([world
                            .call(&read_only_db_uri, "__call__", Args::new([path.clone()]))
                            .await?])
                        .with("uri", Val::Bool(true))
                        .with("timeout", Val::Float(1.0))
                        .with("tracking_path", path.clone()),
                    )
                    .await?]),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA query_only = ON")]),
                    )
                    .await?;
                world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT name FROM sqlite_master LIMIT 1")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.services:StorageProbe",
                    Args::default()
                        .with("status", text("ok"))
                        .with("detail", Val::None),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    if world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite.services:note_storage_error",
                                Args::new([path.clone(), exc.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "persistence.sqlite.services:StorageProbe",
                                Args::default().with("status", text("degraded")).with(
                                    "detail",
                                    world
                                        .look_up("persistence.sqlite.services:STORAGE_CORRUPT")
                                        .await?,
                                ),
                            )
                            .await?,
                        ));
                    }
                    return Ok(Flow::Return(
                        call(
                            world,
                            "persistence.sqlite.services:StorageProbe",
                            Args::default().with("status", text("degraded")).with(
                                "detail",
                                world
                                    .get(
                                        &call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                            ),
                        )
                        .await?,
                    ));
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

/// `persistence.sqlite.services:SQLiteStorageHealth.__init__`
fn sqlite_storage_health_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        world.set(&this, "_path", path.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.services:SQLiteStorageHealth.storage_state`
fn sqlite_storage_health_storage_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let corrupt = Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.services:storage_state",
                    Args::new([world.get(&this, "_path").await?]),
                )
                .await?,
                &world
                    .look_up("persistence.sqlite.services:STORAGE_CORRUPT")
                    .await?,
            )
            .await?,
        );
        Ok(if world.is_true(&corrupt).await? {
            world
                .get(
                    &world
                        .look_up("persistence.sqlite.services:StorageState")
                        .await?,
                    "CORRUPT",
                )
                .await?
        } else {
            world
                .get(
                    &world
                        .look_up("persistence.sqlite.services:StorageState")
                        .await?,
                    "OK",
                )
                .await?
        })
    })
}

/// `persistence.sqlite.services:SQLiteStorageHealth.probe`
fn sqlite_storage_health_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.sqlite.services:probe_state_db",
            Args::new([world.get(&this, "_path").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.services:<lambda>:60`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        Ok(call(
            world,
            "persistence.sqlite.services:SQLiteStorageHealth",
            Args::new([world.get(&store, "store_path").await?]),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.services:probe_state_db", probe_state_db),
    code!(
        "persistence.sqlite.services:SQLiteStorageHealth.__init__",
        sqlite_storage_health_init
    ),
    code!(
        "persistence.sqlite.services:SQLiteStorageHealth.storage_state",
        sqlite_storage_health_storage_state
    ),
    code!(
        "persistence.sqlite.services:SQLiteStorageHealth.probe",
        sqlite_storage_health_probe
    ),
    code!("persistence.sqlite.services:<lambda>:60", lambda),
];
