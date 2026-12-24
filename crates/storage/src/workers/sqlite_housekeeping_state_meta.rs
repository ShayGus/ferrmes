//! `persistence.sqlite.housekeeping.state_meta` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.__init__`
fn sqlite_state_meta_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.get`
fn sqlite_state_meta_repository_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        if !world.is_true(&key).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("state_meta key must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.state_meta:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        "get_meta",
                        Args::new([key.clone()]),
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

/// `persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.set`
fn sqlite_state_meta_repository_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let value = locals.take("value");
        if !world.is_true(&key).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("state_meta key must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.state_meta:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "set_meta",
                    Args::new([key.clone(), value.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.replace`
fn sqlite_state_meta_repository_replace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let expected = locals.take("expected");
        let value = locals.take("value");
        if !world.is_true(&key).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("state_meta key must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.state_meta:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &world.get(&this, "_store").await?,
                                "holder",
                                Args::default(),
                            )
                            .await?,
                        "replace_meta",
                        Args::new([key.clone(), expected.clone(), value.clone()]),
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

/// `persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.set_at_admission_boundary`
fn sqlite_state_meta_repository_set_at_admission_boundary(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.shared("key");
        let encode = locals.shared("encode");
        let expected = locals.shared("expected");
        if !world.is_true(&key.get()).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("state_meta key must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.state_meta:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = Shared::of(world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?);
let write = world.closure("persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.set_at_admission_boundary.<locals>.write", &[], sqlite_state_meta_repository_set_at_admission_boundary_write, vec![Param { name: "conn", kind: "", default: None }], &[("encode", &encode), ("expected", &expected), ("holder", &holder), ("key", &key)]);
return Ok(Flow::Return(world.call(&holder.get(), "_execute_write", Args::new([write.clone()])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.set_at_admission_boundary.<locals>.write`
fn sqlite_state_meta_repository_set_at_admission_boundary_write(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let encode = locals.shared("encode");
        let expected = locals.shared("expected");
        let holder = locals.shared("holder");
        let key = locals.shared("key");
        let seq = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text(
                                "SELECT COALESCE(MAX(seq), 0) FROM session_admissions",
                            )]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        if expected.get().is_none() {
            world
                .call(
                    &holder.get(),
                    "set_meta",
                    Args::new([
                        key.get(),
                        world
                            .call(&encode.get(), "__call__", Args::new([seq.clone()]))
                            .await?,
                    ])
                    .with(
                        "cursor",
                        world.call(&conn, "cursor", Args::default()).await?,
                    ),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(equal(world, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE state_meta SET value = ? WHERE key = ? AND value = ?"), Val::tuple([world.call(&encode.get(), "__call__", Args::new([seq.clone()])).await?, key.get(), expected.get()])])).await?, "rowcount").await?, &Val::Int(1)).await?))
    })
}

/// `persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.list_prefix`
fn sqlite_state_meta_repository_list_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prefix = locals.take("prefix");
        if !world.is_true(&prefix).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("state_meta prefix must be non-empty")]),
                )
                .await?,
            )
            .await);
        }
        let mut rows = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.state_meta:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            rows = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "list_meta_prefix",
                    Args::new([prefix.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &rows).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let key = part_6;
                    let value = part_7;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.housekeeping.state_meta:StateMetaEntry",
                            Args::new([key.clone(), value.clone()]),
                        )
                        .await?,
                    );
                }
                all_3
            })]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.__init__",
        sqlite_state_meta_repository_init
    ),
    code!(
        "persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.get",
        sqlite_state_meta_repository_get
    ),
    code!(
        "persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.set",
        sqlite_state_meta_repository_set
    ),
    code!(
        "persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.replace",
        sqlite_state_meta_repository_replace
    ),
    code!(
        "persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.set_at_admission_boundary",
        sqlite_state_meta_repository_set_at_admission_boundary
    ),
    code!(
        "persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.set_at_admission_boundary.<locals>.write",
        sqlite_state_meta_repository_set_at_admission_boundary_write
    ),
    code!(
        "persistence.sqlite.housekeeping.state_meta:SQLiteStateMetaRepository.list_prefix",
        sqlite_state_meta_repository_list_prefix
    ),
];
