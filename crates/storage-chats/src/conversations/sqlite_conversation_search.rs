//! `persistence.sqlite.conversation.search` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation.search:_optional_list`
fn optional_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        Ok(if values.is_none() {
            Val::None
        } else {
            call(world, "builtins:list", Args::new([values.clone()])).await?
        })
    })
}

/// `persistence.sqlite.conversation.search:_hit`
fn hit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        let message_id = world.call(&match_, "get", Args::new([text("id")])).await?;
        let session_id = world
            .call(&match_, "get", Args::new([text("session_id")]))
            .await?;
        call(
            world,
            "persistence.sqlite.conversation.search:SearchHit",
            Args::default()
                .with(
                    "message_id",
                    if !message_id.is_none() {
                        call(
                            world,
                            "persistence.sqlite.conversation.search:MessageId",
                            Args::new([call(
                                world,
                                "builtins:int",
                                Args::new([message_id.clone()]),
                            )
                            .await?]),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                )
                .with(
                    "session_id",
                    if !session_id.is_none() {
                        call(
                            world,
                            "persistence.sqlite.conversation.search:SessionId",
                            Args::new([session_id.clone()]),
                        )
                        .await?
                    } else {
                        Val::None
                    },
                )
                .with(
                    "role",
                    world
                        .call(&match_, "get", Args::new([text("role")]))
                        .await?,
                )
                .with(
                    "snippet",
                    world
                        .call(&match_, "get", Args::new([text("snippet")]))
                        .await?,
                )
                .with(
                    "timestamp",
                    world
                        .call(&match_, "get", Args::new([text("timestamp")]))
                        .await?,
                )
                .with(
                    "tool_name",
                    world
                        .call(&match_, "get", Args::new([text("tool_name")]))
                        .await?,
                )
                .with(
                    "source",
                    world
                        .call(&match_, "get", Args::new([text("source")]))
                        .await?,
                )
                .with(
                    "model",
                    world
                        .call(&match_, "get", Args::new([text("model")]))
                        .await?,
                )
                .with(
                    "session_started",
                    world
                        .call(&match_, "get", Args::new([text("session_started")]))
                        .await?,
                )
                .with(
                    "context",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(world, &{
                                let first_4 = world
                                    .call(&match_, "get", Args::new([text("context")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    Val::tuple([])
                                }
                            })
                            .await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let row = thing_3;
                                all_1.push(
                                    call(
                                        world,
                                        "persistence.sqlite.conversation.search:SearchContext",
                                        Args::new([
                                            item(world, &row, &text("role")).await?,
                                            item(world, &row, &text("content")).await?,
                                        ]),
                                    )
                                    .await?,
                                );
                            }
                            all_1
                        })]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.search:SQLiteSessionSearch.__init__`
fn sqlite_session_search_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.search:SQLiteSessionSearch.rebuild_search_index`
fn sqlite_session_search_rebuild_search_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.search:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let foreign_holders = world.call(&holder, "_foreign_state_db_holders", Args::default()).await?;
if world.is_true(&foreign_holders).await? {
world.call(&world.look_up("persistence.sqlite.conversation.search:logger").await?, "warning", Args::new([text("Skipping Session DB FTS rebuild while foreign processes hold the database or WAL sidecars (%s); canonical transcript writes remain available."), foreign_holders.clone()])).await?;
return Ok(Flow::Return(Val::Int(0)));
}
return Ok(Flow::Return(call(world, "persistence.sqlite.conversation.search:rebuild_fts", Args::new([holder.clone()])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation.search:SQLiteSessionSearch.retry_deferred_search_recovery`
fn sqlite_session_search_retry_deferred_search_recovery(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.search:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let ensure_uid_index = world
                .look_up("persistence.sqlite.conversation._store.uid_projection:ensure_uid_index")
                .await?;
            world
                .call(&ensure_uid_index, "__call__", Args::new([holder.clone()]))
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation.search:retry_deferred_fts_recovery",
                    Args::new([holder.clone()]),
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

/// `persistence.sqlite.conversation.search:SQLiteSessionSearch.search_messages`
fn sqlite_session_search_search_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let query = locals.take("query");
        let source_filter = locals.take("source_filter");
        let exclude_sources = locals.take("exclude_sources");
        let role_filter = locals.take("role_filter");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let sort = locals.take("sort");
        let include_inactive = locals.take("include_inactive");
        let fields = locals.take("fields");
        let after_ts = locals.take("after_ts");
        let before_ts = locals.take("before_ts");
        let session_ids = locals.take("session_ids");
        let compacted_in_session = locals.take("compacted_in_session");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut matches = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.search:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            matches = call(
                world,
                "persistence.sqlite.conversation.search:search_messages",
                Args::new([holder.clone(), query.clone()])
                    .with(
                        "source_filter",
                        call(
                            world,
                            "persistence.sqlite.conversation.search:_optional_list",
                            Args::new([source_filter.clone()]),
                        )
                        .await?,
                    )
                    .with(
                        "exclude_sources",
                        call(
                            world,
                            "persistence.sqlite.conversation.search:_optional_list",
                            Args::new([exclude_sources.clone()]),
                        )
                        .await?,
                    )
                    .with(
                        "role_filter",
                        call(
                            world,
                            "persistence.sqlite.conversation.search:_optional_list",
                            Args::new([role_filter.clone()]),
                        )
                        .await?,
                    )
                    .with("limit", limit.clone())
                    .with("offset", offset.clone())
                    .with(
                        "sort",
                        item(
                            world,
                            &world
                                .look_up("persistence.sqlite.conversation.search:_SORT")
                                .await?,
                            &sort,
                        )
                        .await?,
                    )
                    .with("include_inactive", include_inactive.clone())
                    .with("fields", fields.clone())
                    .with("after_ts", after_ts.clone())
                    .with("before_ts", before_ts.clone())
                    .with(
                        "session_ids",
                        call(
                            world,
                            "persistence.sqlite.conversation.search:_optional_list",
                            Args::new([session_ids.clone()]),
                        )
                        .await?,
                    )
                    .with("compacted_in_session", compacted_in_session.clone()),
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
                let mut each_4 = Each::of(world, &matches).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let match_ = thing_5;
                    all_3.push(
                        call(
                            world,
                            "persistence.sqlite.conversation.search:_hit",
                            Args::new([match_.clone()]),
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

/// `persistence.sqlite.conversation.search:SQLiteSessionSearch.any_term_query`
fn sqlite_session_search_any_term_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let query = locals.take("query");
        call(
            world,
            "persistence.sqlite.conversation.search:_or_relaxed_query",
            Args::new([call(
                world,
                "persistence.sqlite.conversation.search:_sanitize_fts5_query",
                Args::new([{
                    let first_1 = query.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation.search:SQLiteSessionSearch.search_index_rebuild_status`
fn sqlite_session_search_search_index_rebuild_status(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let holder = world
            .call(
                &world.get(&this, "_store").await?,
                "holder",
                Args::default(),
            )
            .await?;
        let mut status = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation.search:refusals",
            Args::new([holder.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            status = call(
                world,
                "persistence.sqlite.conversation.search:fts_rebuild_status",
                Args::new([holder.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if status.is_none() {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.conversation.search:SearchIndexRebuildStatus",
                Args::default()
                    .with("total", item(world, &status, &text("total")).await?)
                    .with("indexed", item(world, &status, &text("indexed")).await?),
            )
            .await?
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation.search:_optional_list",
        optional_list
    ),
    code!("persistence.sqlite.conversation.search:_hit", hit),
    code!(
        "persistence.sqlite.conversation.search:SQLiteSessionSearch.__init__",
        sqlite_session_search_init
    ),
    code!(
        "persistence.sqlite.conversation.search:SQLiteSessionSearch.rebuild_search_index",
        sqlite_session_search_rebuild_search_index
    ),
    code!(
        "persistence.sqlite.conversation.search:SQLiteSessionSearch.retry_deferred_search_recovery",
        sqlite_session_search_retry_deferred_search_recovery
    ),
    code!(
        "persistence.sqlite.conversation.search:SQLiteSessionSearch.search_messages",
        sqlite_session_search_search_messages
    ),
    code!(
        "persistence.sqlite.conversation.search:SQLiteSessionSearch.any_term_query",
        sqlite_session_search_any_term_query
    ),
    code!(
        "persistence.sqlite.conversation.search:SQLiteSessionSearch.search_index_rebuild_status",
        sqlite_session_search_search_index_rebuild_status
    ),
];
