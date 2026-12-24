//! `persistence.conversation.search` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.conversation.search:SearchIndexRebuildStatus.__post_init__`
fn search_index_rebuild_status_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ordered(
            world,
            &world.get(&this, "total").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("SearchIndexRebuildStatus.total must be positive; no rebuild is pending otherwise")])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.search:SearchIndexRebuildStatus.percent`
fn search_index_rebuild_status_percent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:min",
            Args::new([
                Val::Int(100),
                call(
                    world,
                    "builtins:int",
                    Args::new([op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Mul,
                            &Val::Int(100),
                            &world.get(&this, "indexed").await?,
                        )
                        .await?,
                        &world.get(&this, "total").await?,
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `persistence.conversation.search:SessionSearch.rebuild_search_index`
fn session_search_rebuild_search_index(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.search:SessionSearch.retry_deferred_search_recovery`
fn session_search_retry_deferred_search_recovery(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.search:SessionSearch.search_messages`
fn session_search_search_messages(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.search:SessionSearch.any_term_query`
fn session_search_any_term_query(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.search:SessionSearch.search_index_rebuild_status`
fn session_search_search_index_rebuild_status(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.conversation.search:SearchIndexRebuildStatus.__post_init__",
        search_index_rebuild_status_post_init
    ),
    code!(
        "persistence.conversation.search:SearchIndexRebuildStatus.percent",
        search_index_rebuild_status_percent
    ),
    code!(
        "persistence.conversation.search:SessionSearch.rebuild_search_index",
        session_search_rebuild_search_index
    ),
    code!(
        "persistence.conversation.search:SessionSearch.retry_deferred_search_recovery",
        session_search_retry_deferred_search_recovery
    ),
    code!(
        "persistence.conversation.search:SessionSearch.search_messages",
        session_search_search_messages
    ),
    code!(
        "persistence.conversation.search:SessionSearch.any_term_query",
        session_search_any_term_query
    ),
    code!(
        "persistence.conversation.search:SessionSearch.search_index_rebuild_status",
        session_search_search_index_rebuild_status
    ),
];
