//! `persistence.sqlite.conversation._store.api_content` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.api_content:set_latest_user_api_content`
fn set_latest_user_api_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let content = locals.take("content");
        let api_content = locals.take("api_content");
        let scrub_surrogates = world
            .look_up("persistence.sqlite.conversation._store.messages_sql:_scrub_surrogates")
            .await?;
        world.call(&holder, "_write_rowcount", Args::new([text("UPDATE messages SET api_content = ? WHERE id = (SELECT id FROM messages WHERE session_id = ? AND role = 'user' AND active = 1 ORDER BY id DESC LIMIT 1) AND content IS ?"), Val::tuple([world.call(&scrub_surrogates, "__call__", Args::new([api_content.clone()])).await?, session_id.clone(), call(world, "persistence.sqlite.conversation._store.api_content:_encode_content", Args::new([content.clone()])).await?])])).await
    })
}

/// `persistence.sqlite.conversation._store.api_content:set_message_api_content`
fn set_message_api_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row_id = locals.take("row_id");
        let content = locals.take("content");
        let api_content = locals.take("api_content");
        let scrub_surrogates = world
            .look_up("persistence.sqlite.conversation._store.messages_sql:_scrub_surrogates")
            .await?;
        if !world.is_true(&session_id).await?
            || world
                .is_instance(&row_id, &world.name("builtins:bool")?)
                .await?
            || !(world
                .is_instance(&row_id, &world.name("builtins:int")?)
                .await?)
            || (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::Int(0));
        }
        world.call(&holder, "_write_rowcount", Args::new([text("UPDATE messages SET api_content = ? WHERE id = ? AND session_id = ? AND role = 'user' AND active = 1 AND content IS ?"), Val::tuple([world.call(&scrub_surrogates, "__call__", Args::new([api_content.clone()])).await?, row_id.clone(), session_id.clone(), call(world, "persistence.sqlite.conversation._store.api_content:_encode_content", Args::new([content.clone()])).await?])])).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.api_content:set_latest_user_api_content",
        set_latest_user_api_content
    ),
    code!(
        "persistence.sqlite.conversation._store.api_content:set_message_api_content",
        set_message_api_content
    ),
];
