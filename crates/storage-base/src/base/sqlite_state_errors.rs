//! `persistence.sqlite._state.errors` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.errors:_is_no_more_rows`
fn is_no_more_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("no more rows available"),
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite._state.errors:is_transient_sqlite_error`
fn is_transient_sqlite_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_6 = Val::Bool(
                world
                    .is_instance(&exc, &world.look_up("sqlite3:OperationalError").await?)
                    .await?,
            );
            if world.is_true(&first_6).await? {
                {
                    let first_5 = call(
                        world,
                        "persistence.sqlite._state.errors:is_sqlite_lock_error",
                        Args::new([exc.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::Bool({
                            let mut found_1 = false;
                            let mut each_3 = Each::of(world, &world.look_up("persistence.sqlite._state.errors:_TRANSIENT_SQLITE_MARKERS").await?).await?;
                            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                                let marker = thing_4;
                                if contains(
                                    world,
                                    &world
                                        .call(
                                            &call(world, "builtins:str", Args::new([exc.clone()]))
                                                .await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                    &marker,
                                )
                                .await?
                                {
                                    found_1 = true;
                                    break 'search_2;
                                }
                            }
                            found_1
                        })
                    }
                }
            } else {
                first_6
            }
        })
    })
}

/// `persistence.sqlite._state.errors:is_malformed_schema_error`
fn is_malformed_schema_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(&exc, &world.look_up("sqlite3:DatabaseError").await?)
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .look_up("persistence.sqlite._state.errors:_MALFORMED_SCHEMA_MARKERS")
                            .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let marker = thing_4;
                        if contains(
                            world,
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &marker,
                        )
                        .await?
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `persistence.sqlite._state.errors:CompressionSessionClosedError.__init__`
fn compression_session_closed_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        world.set(&this, "session_id", session_id.clone()).await?;
        world.call(&call(world, "builtins:super", Args::new([world.class_value("persistence.sqlite._state.errors:CompressionSessionClosedError"), this.clone()])).await?, "__init__", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Session ");
shown_1 += &shown(world, &session_id, 'r', "").await?;
shown_1.push_str(" is closed by compression; adopt its live continuation before appending messages");
Val::from(shown_1) }])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.errors:classify_persistence_error`
fn classify_persistence_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc_or_str = locals.take("exc_or_str");
        if exc_or_str.is_none() {
            return Ok(text("unknown"));
        }
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite._state.errors:_PERSISTENCE_CAUSE_BY_TYPE")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let exc_type = part_3;
            let cause = part_4;
            if world.is_instance(&exc_or_str, &exc_type).await? {
                return Ok(cause.clone());
            }
        }
        call(
            world,
            "persistence.sqlite._state.errors:_classify_storage_error",
            Args::new([exc_or_str.clone()]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._state.errors:_is_no_more_rows",
        is_no_more_rows
    ),
    code!(
        "persistence.sqlite._state.errors:is_transient_sqlite_error",
        is_transient_sqlite_error
    ),
    code!(
        "persistence.sqlite._state.errors:is_malformed_schema_error",
        is_malformed_schema_error
    ),
    code!(
        "persistence.sqlite._state.errors:CompressionSessionClosedError.__init__",
        compression_session_closed_error_init
    ),
    code!(
        "persistence.sqlite._state.errors:classify_persistence_error",
        classify_persistence_error
    ),
];
