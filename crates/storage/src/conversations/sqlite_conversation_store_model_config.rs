//! `persistence.sqlite.conversation._store.model_config` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.model_config:update_conversation_model_config_value`
fn update_conversation_model_config_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.shared("db");
        let session_id = locals.shared("session_id");
        let key = locals.shared("key");
        let update = locals.shared("update");
        let parse_model_config = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.sessions:_parse_model_config")
                .await?,
        );
        let do_ = world.closure("persistence.sqlite.conversation._store.model_config:update_conversation_model_config_value.<locals>._do", &[], update_conversation_model_config_value_do, vec![Param { name: "conn", kind: "", default: None }], &[("_parse_model_config", &parse_model_config), ("db", &db), ("key", &key), ("session_id", &session_id), ("update", &update)]);
        world
            .call(&db.get(), "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.model_config:update_conversation_model_config_value.<locals>._do`
fn update_conversation_model_config_value_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let parse_model_config = locals.shared("_parse_model_config");
        let db = locals.shared("db");
        let key = locals.shared("key");
        let session_id = locals.shared("session_id");
        let update = locals.shared("update");
        let tip = call(
            world,
            "persistence.sqlite.conversation._store.model_config:_compression_tip_on",
            Args::new([db.get(), conn.clone(), session_id.get()]),
        )
        .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT model_config FROM sessions WHERE id = ?"),
                            Val::tuple([tip.clone()]),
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
        let config = world
            .call(
                &parse_model_config.get(),
                "__call__",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?;
        let mut value = Val::None;
        if {
            value = world
                .call(
                    &update.get(),
                    "__call__",
                    Args::new([world.call(&config, "get", Args::new([key.get()])).await?]),
                )
                .await?;
            value.clone()
        }
        .is_none()
        {
            world
                .call(&config, "pop", Args::new([key.get(), Val::None]))
                .await?;
        } else {
            let new_1 = value.clone();
            put_item(world, &config, &key.get(), new_1).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET model_config = ? WHERE id = ?"),
                    Val::tuple([
                        call(world, "json:dumps", Args::new([config.clone()])).await?,
                        tip.clone(),
                    ]),
                ]),
            )
            .await?;
        Ok(tip.clone())
    })
}

/// `persistence.sqlite.conversation._store.model_config:session_ids_with_model_config_key`
fn session_ids_with_model_config_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let key = locals.take("key");
        let mut rows = Val::None;
        let scope_1 = world.call(&db, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SELECT id FROM sessions WHERE ");
shown_4 += &shown(world, &call(world, "persistence.sqlite.conversation._store.model_config:_sql_json_extract", Args::new([text("model_config"), op(world, Op::Add, &text("$."), &key).await?])).await?, ' ', "").await?;
shown_4.push_str(" IS NOT NULL ORDER BY started_at DESC");
Val::from(shown_4) }])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &rows).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let row = thing_7;
                all_5.push(item(world, &row, &text("id")).await?);
            }
            all_5
        }))
    })
}

/// `persistence.sqlite.conversation._store.model_config:recent_model_config_key_ids`
fn recent_model_config_key_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let key = locals.take("key");
        let limit = locals.take("limit");
        if ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(list(vec![]));
        }
        let mut rows = Val::None;
        let scope_1 = world.call(&db, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SELECT id FROM sessions WHERE ");
shown_4 += &shown(world, &call(world, "persistence.sqlite.conversation._store.model_config:_sql_json_extract", Args::new([text("model_config"), op(world, Op::Add, &text("$."), &key).await?])).await?, ' ', "").await?;
shown_4.push_str(" IS NOT NULL AND COALESCE(end_reason, '') != 'compression' ORDER BY started_at DESC LIMIT ?");
Val::from(shown_4) }, Val::tuple([call(world, "builtins:int", Args::new([limit.clone()])).await?])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &rows).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let row = thing_7;
                all_5.push(item(world, &row, &text("id")).await?);
            }
            all_5
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.model_config:update_conversation_model_config_value",
        update_conversation_model_config_value
    ),
    code!(
        "persistence.sqlite.conversation._store.model_config:update_conversation_model_config_value.<locals>._do",
        update_conversation_model_config_value_do
    ),
    code!(
        "persistence.sqlite.conversation._store.model_config:session_ids_with_model_config_key",
        session_ids_with_model_config_key
    ),
    code!(
        "persistence.sqlite.conversation._store.model_config:recent_model_config_key_ids",
        recent_model_config_key_ids
    ),
];
