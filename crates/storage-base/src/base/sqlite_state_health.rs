//! `persistence.sqlite._state.health` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.health:_key`
fn key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        call(
            world,
            "builtins:str",
            Args::new([world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "persistence.sqlite._state.health:Path",
                                Args::new([db_path.clone()]),
                            )
                            .await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?,
                    "resolve",
                    Args::default().with("strict", Val::Bool(false)),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite._state.health:is_structural_corruption_error`
fn is_structural_corruption_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_3 = Val::Bool(
                world
                    .is_instance(&exc, &world.look_up("sqlite3:DatabaseError").await?)
                    .await?,
            );
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(!(world.is_true(&call(world, "persistence.sqlite._state.health:is_fts_scoped_corruption_error", Args::new([exc.clone()])).await?).await?));
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(!(world.is_true(&call(world, "persistence.sqlite._state.health:is_malformed_schema_error", Args::new([exc.clone()])).await?).await?));
                            if world.is_true(&first_1).await? {
                                Val::Bool(equal(world, &call(world, "persistence.sqlite._state.health:classify_persistence_error", Args::new([exc.clone()])).await?, &text("corrupt")).await?)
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
        })
    })
}

/// `persistence.sqlite._state.health:mark_storage_corrupt`
fn mark_storage_corrupt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let reason = locals.take("reason");
        let key = call(
            world,
            "persistence.sqlite._state.health:_key",
            Args::new([db_path.clone()]),
        )
        .await?;
        let scope_1 = world
            .look_up("persistence.sqlite._state.health:_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(
                world,
                &world
                    .look_up("persistence.sqlite._state.health:_corrupt")
                    .await?,
                &key,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            let new_3 = call(world, "builtins:str", Args::new([reason.clone()])).await?;
            put_item(
                world,
                &world
                    .look_up("persistence.sqlite._state.health:_corrupt")
                    .await?,
                &key,
                new_3,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.call(&world.look_up("persistence.sqlite._state.health:logger").await?, "error", Args::new([text("state.db at %s is structurally corrupt (%s); session storage is reported as corrupt until Hermes restarts on a recovered or restored file. Stop Hermes, then run `hermes sessions recover --source %s --inspect-only` or restore a snapshot."), db_path.clone(), reason.clone(), db_path.clone()])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.health:note_storage_error`
fn note_storage_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let exc = locals.take("exc");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite._state.health:is_structural_corruption_error",
                    Args::new([exc.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "persistence.sqlite._state.health:mark_storage_corrupt",
            Args::new([db_path.clone(), exc.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite._state.health:storage_state`
fn storage_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let scope_1 = world
            .look_up("persistence.sqlite._state.health:_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                if contains(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.health:_corrupt")
                        .await?,
                    &call(
                        world,
                        "persistence.sqlite._state.health:_key",
                        Args::new([db_path.clone()]),
                    )
                    .await?,
                )
                .await?
                {
                    world
                        .look_up("persistence.sqlite._state.health:STORAGE_CORRUPT")
                        .await?
                } else {
                    world
                        .look_up("persistence.sqlite._state.health:STORAGE_OK")
                        .await?
                },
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

/// `persistence.sqlite._state.health:storage_corrupt_reason`
fn storage_corrupt_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let scope_1 = world
            .look_up("persistence.sqlite._state.health:_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.health:_corrupt")
                            .await?,
                        "get",
                        Args::new([call(
                            world,
                            "persistence.sqlite._state.health:_key",
                            Args::new([db_path.clone()]),
                        )
                        .await?]),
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

/// `persistence.sqlite._state.health:reset_storage_state`
fn reset_storage_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let scope_1 = world
            .look_up("persistence.sqlite._state.health:_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if db_path.is_none() {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.health:_corrupt")
                            .await?,
                        "clear",
                        Args::default(),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.health:_corrupt")
                            .await?,
                        "pop",
                        Args::new([
                            call(
                                world,
                                "persistence.sqlite._state.health:_key",
                                Args::new([db_path.clone()]),
                            )
                            .await?,
                            Val::None,
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite._state.health:_key", key),
    code!(
        "persistence.sqlite._state.health:is_structural_corruption_error",
        is_structural_corruption_error
    ),
    code!(
        "persistence.sqlite._state.health:mark_storage_corrupt",
        mark_storage_corrupt
    ),
    code!(
        "persistence.sqlite._state.health:note_storage_error",
        note_storage_error
    ),
    code!(
        "persistence.sqlite._state.health:storage_state",
        storage_state
    ),
    code!(
        "persistence.sqlite._state.health:storage_corrupt_reason",
        storage_corrupt_reason
    ),
    code!(
        "persistence.sqlite._state.health:reset_storage_state",
        reset_storage_state
    ),
];
