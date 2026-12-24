//! `persistence.sqlite.gateway._routes` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway._routes:_sql_in_window`
fn sql_in_window(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expr = locals.take("expr");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("(SELECT _win.v FROM (SELECT ");
            shown_1 += &shown(world, &expr, ' ', "").await?;
            shown_1.push_str(" AS v) _win WHERE _win.v ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.gateway._routes:_SQL_IN_WINDOW")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.gateway._routes:_sql_freshest_of`
fn sql_freshest_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let activity = locals.take("activity");
        let session_id_expr = locals.take("session_id_expr");
        let started = locals.take("started");
        let msg_max = {
            let mut shown_1 = String::new();
            shown_1.push_str("(SELECT MAX(_act_m.timestamp) FROM messages _act_m INDEXED BY idx_messages_session WHERE _act_m.session_id = ");
            shown_1 += &shown(world, &session_id_expr, ' ', "").await?;
            shown_1.push_str(" AND _act_m.timestamp ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.gateway._routes:_SQL_IN_WINDOW")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("COALESCE((SELECT MAX(_act_v.v) FROM (SELECT ");
            shown_2 += &shown(world, &activity, ' ', "").await?;
            shown_2.push_str(" AS v UNION ALL SELECT ");
            shown_2 += &shown(world, &msg_max, ' ', "").await?;
            shown_2.push_str(") _act_v WHERE _act_v.v ");
            shown_2 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.gateway._routes:_SQL_IN_WINDOW")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("), ");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._routes:_sql_in_window",
                    Args::new([started.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(")");
            Val::from(shown_2)
        })
    })
}

/// `persistence.sqlite.gateway._routes:_sql_session_last_active`
fn sql_session_last_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        call(
            world,
            "persistence.sqlite.gateway._routes:_sql_freshest_of",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &alias, ' ', "").await?;
                    shown_1.push_str(".last_activity_at");
                    Val::from(shown_1)
                },
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &alias, ' ', "").await?;
                    shown_2.push_str(".id");
                    Val::from(shown_2)
                },
                {
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &alias, ' ', "").await?;
                    shown_3.push_str(".started_at");
                    Val::from(shown_3)
                },
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._routes:route_fence_key`
fn route_fence_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let namespace = locals.take("namespace");
        let session_id = locals.take("session_id");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.gateway._routes:ROUTE_FENCE_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(world, &namespace, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &session_id, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.gateway._routes:route_retired_sql`
fn route_retired_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry_expr = locals.take("entry_expr");
        let ns_expr = locals.take("ns_expr");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("(\n    EXISTS (SELECT 1 FROM state_meta m\n             WHERE m.key = :retired_prefix || json_extract(");
            shown_1 += &shown(world, &entry_expr, ' ', "").await?;
            shown_1.push_str(", '$.session_id')\n               AND (");
            shown_1 += &shown(world, &ns_expr, ' ', "").await?;
            shown_1.push_str(" = 'main' OR NOT CASE WHEN json_valid(m.value)\n                                             THEN json_extract(m.value, '$.own') IS NOT NULL ELSE 0 END))\n    OR EXISTS (SELECT 1 FROM state_meta f\n                WHERE f.key = :fence_prefix || ");
            shown_1 += &shown(world, &ns_expr, ' ', "").await?;
            shown_1.push_str(" || ':' || json_extract(");
            shown_1 += &shown(world, &entry_expr, ' ', "").await?;
            shown_1.push_str(", '$.session_id')\n                  AND NOT CASE WHEN json_valid(f.value)\n                               THEN coalesce(json_extract(f.value, '$.expires')\n                                             AND json_extract(f.value, '$.retired_at') < :now - :horizon, 0)\n                               ELSE 0 END\n                  AND (");
            shown_1 += &shown(world, &ns_expr, ' ', "").await?;
            shown_1.push_str(" != 'main' OR NOT EXISTS (\n                          SELECT 1 FROM sessions s WHERE s.id = json_extract(");
            shown_1 += &shown(world, &entry_expr, ' ', "").await?;
            shown_1.push_str(", '$.session_id')))))");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.gateway._routes:route_retired_params`
fn route_retired_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_key = locals.take("session_key");
        let entry_json = locals.take("entry_json");
        let now = locals.take("now");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("entry"), entry_json.clone());
            new_1.put(
                text("ns"),
                call(
                    world,
                    "persistence.sqlite.gateway._routes:route_namespace",
                    Args::new([session_key.clone()]),
                )
                .await?,
            );
            new_1.put(text("now"), now.clone());
            new_1.put(
                text("horizon"),
                world
                    .look_up("persistence.sqlite.gateway._routes:RETRY_HORIZON_S")
                    .await?,
            );
            new_1.put(
                text("retired_prefix"),
                world
                    .look_up("persistence.sqlite.gateway._routes:RETIRED_PREFIX")
                    .await?,
            );
            new_1.put(
                text("fence_prefix"),
                world
                    .look_up("persistence.sqlite.gateway._routes:ROUTE_FENCE_PREFIX")
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.gateway._routes:route_save_batches`
fn route_save_batches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let routes = locals.take("routes");
        let size = locals.take("size");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([
                        Val::Int(0),
                        call(world, "builtins:len", Args::new([routes.clone()])).await?,
                        size.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let start = thing_3;
                all_1.push(
                    call(
                        world,
                        "json:dumps",
                        Args::new([list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(
                                world,
                                &item(
                                    world,
                                    &routes,
                                    &slice(
                                        world,
                                        start.clone(),
                                        op(world, Op::Add, &start, &size).await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let [part_7, part_8] = unpack(world, &thing_6).await?;
                                let key = part_7;
                                let entry = part_8;
                                all_4.push({
                                    let new_9 = NewDict::default();
                                    new_9.put(text("key"), key.clone());
                                    new_9.put(text("entry"), entry.clone());
                                    new_9.put(
                                        text("ns"),
                                        call(
                                            world,
                                            "persistence.sqlite.gateway._routes:route_namespace",
                                            Args::new([key.clone()]),
                                        )
                                        .await?,
                                    );
                                    new_9.done()
                                });
                            }
                            all_4
                        })]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.gateway._routes:route_retired_many_params`
fn route_retired_many_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wanted = locals.take("wanted");
        let now = locals.take("now");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("wanted"), wanted.clone());
            new_1.put(text("now"), now.clone());
            new_1.put(
                text("horizon"),
                world
                    .look_up("persistence.sqlite.gateway._routes:RETRY_HORIZON_S")
                    .await?,
            );
            new_1.put(
                text("retired_prefix"),
                world
                    .look_up("persistence.sqlite.gateway._routes:RETIRED_PREFIX")
                    .await?,
            );
            new_1.put(
                text("fence_prefix"),
                world
                    .look_up("persistence.sqlite.gateway._routes:ROUTE_FENCE_PREFIX")
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.sqlite.gateway._routes:fence_shared_routes`
fn fence_shared_routes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let namespace = locals.take("namespace");
        let session_ids = locals.take("session_ids");
        let mut expiring = locals.take("expiring");
        call(
            world,
            "persistence.sqlite.gateway._routes:_reclaim_expired",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.gateway._routes:ROUTE_FENCE_PREFIX")
                    .await?,
                op(
                    world,
                    Op::Sub,
                    &call(world, "time:time", Args::default()).await?,
                    &world
                        .look_up("persistence.sqlite.gateway._routes:RETRY_HORIZON_S")
                        .await?,
                )
                .await?,
            ]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:set", Args::new([expiring.clone()])).await?,
                NewDict::default().done(),
            ]),
        )
        .await?;
        expiring = part_1;
        let owned = part_2;
        let mut name = Val::None;
        let mut each_3 = Each::of(world, &session_ids).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let sid = thing_4;
            let names = set(world, vec![namespace.clone()]).await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM sessions WHERE id=?"),
                                        Val::tuple([sid.clone()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                world.call(&names, "add", Args::new([text("main")])).await?;
            }
            let mut each_5 = Each::of(world, &names).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                name = thing_6;
                call(
                    world,
                    "persistence.sqlite.gateway._routes:_mark_retired",
                    Args::new([
                        conn.clone(),
                        call(
                            world,
                            "persistence.sqlite.gateway._routes:route_fence_key",
                            Args::new([name.clone(), sid.clone()]),
                        )
                        .await?,
                    ])
                    .with(
                        "expires",
                        Val::Bool(contains(world, &expiring, &sid).await?),
                    ),
                )
                .await?;
            }
            put_item(world, &owned, &sid, names.clone()).await?;
        }
        let mut each_7 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text(
                                "SELECT scope,session_key,entry_json FROM gateway_routing",
                            )]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let row = thing_8;
            if contains(
                world,
                &world
                    .call(
                        &owned,
                        "get",
                        Args::new([
                            call(
                                world,
                                "persistence.sqlite.gateway._routes:entry_session_id",
                                Args::new([item(world, &row, &text("entry_json")).await?]),
                            )
                            .await?,
                            Val::tuple([]),
                        ]),
                    )
                    .await?,
                &call(
                    world,
                    "persistence.sqlite.gateway._routes:route_namespace",
                    Args::new([item(world, &row, &text("session_key")).await?]),
                )
                .await?,
            )
            .await?
            {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM gateway_routing WHERE scope=? AND session_key=?"),
                            Val::tuple([
                                item(world, &row, &text("scope")).await?,
                                item(world, &row, &text("session_key")).await?,
                            ]),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._routes:_reclaim_expired`
fn reclaim_expired(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let prefix = locals.take("prefix");
        let cutoff = locals.take("cutoff");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("DELETE FROM state_meta WHERE key GLOB ? AND ");
                        shown_1 += &shown(
                            world,
                            &world
                                .look_up("persistence.sqlite.gateway._routes:_EXPIRED")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(" AND json_extract(value, '$.expires')");
                        Val::from(shown_1)
                    },
                    Val::tuple([
                        op(world, Op::Add, &prefix, &text("*")).await?,
                        cutoff.clone(),
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._routes:apply_telegram_topic_migration`
fn apply_telegram_topic_migration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let do_ = world.closure(
            "persistence.sqlite.gateway._routes:apply_telegram_topic_migration.<locals>._do",
            &[],
            apply_telegram_topic_migration_do,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[],
        );
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._routes:apply_telegram_topic_migration.<locals>._do`
fn apply_telegram_topic_migration_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.gateway._routes:_TOPIC_TABLES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let table = part_3;
            let columns = part_4;
            let ddl = part_5;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("CREATE TABLE IF NOT EXISTS ");
                        shown_6 += &shown(world, &table, ' ', "").await?;
                        shown_6.push_str(" (");
                        shown_6 += &shown(world, &ddl, ' ', "").await?;
                        shown_6.push_str(")");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            let have = set(world, {
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(
                    world,
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10.push_str("PRAGMA table_info('");
                                shown_10 += &shown(world, &table, ' ', "").await?;
                                shown_10.push_str("')");
                                Val::from(shown_10)
                            }]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let row = thing_9;
                    all_7.push(item(world, &row, &Val::Int(1)).await?);
                }
                all_7
            })
            .await?;
            if contains(world, &have, &text("profile_name")).await? {
                continue;
            }
            let legacy_columns = world
                .call(
                    &columns,
                    "replace",
                    Args::new([text("profile_name, "), text(""), Val::Int(1)]),
                )
                .await?;
            let live = if contains(world, &columns, &text("session_id")).await? {
                text(" WHERE EXISTS (SELECT 1 FROM sessions s WHERE s.id = session_id)")
            } else {
                text("")
            };
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("DROP TABLE IF EXISTS ");
                        shown_11 += &shown(world, &table, ' ', "").await?;
                        shown_11.push_str("_new");
                        Val::from(shown_11)
                    }]),
                )
                .await?;
            call(
                world,
                "persistence.sqlite.gateway._routes:_rebuild_table",
                Args::new([
                    world.call(&conn, "cursor", Args::default()).await?,
                    table.clone(),
                    {
                        let mut shown_12 = String::new();
                        shown_12 += &shown(world, &table, ' ', "").await?;
                        shown_12.push_str("_legacy");
                        Val::from(shown_12)
                    },
                    {
                        let mut shown_13 = String::new();
                        shown_13.push_str("CREATE TABLE ");
                        shown_13 += &shown(world, &table, ' ', "").await?;
                        shown_13.push_str(" (");
                        shown_13 += &shown(world, &ddl, ' ', "").await?;
                        shown_13.push_str(")");
                        Val::from(shown_13)
                    },
                    {
                        let mut shown_14 = String::new();
                        shown_14.push_str("INSERT INTO ");
                        shown_14 += &shown(world, &table, ' ', "").await?;
                        shown_14.push_str(" (");
                        shown_14 += &shown(world, &columns, ' ', "").await?;
                        shown_14.push_str(") SELECT 'default', ");
                        shown_14 += &shown(world, &legacy_columns, ' ', "").await?;
                        shown_14.push_str(" FROM ");
                        shown_14 += &shown(world, &table, ' ', "").await?;
                        shown_14.push_str("_legacy");
                        shown_14 += &shown(world, &live, ' ', "").await?;
                        Val::from(shown_14)
                    },
                ]),
            )
            .await?;
        }
        world.call(&conn, "execute", Args::new([text("CREATE UNIQUE INDEX IF NOT EXISTS idx_telegram_dm_topic_bindings_session ON telegram_dm_topic_bindings(session_id)")])).await?;
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_telegram_dm_topic_bindings_user ON telegram_dm_topic_bindings(profile_name, user_id, chat_id)")])).await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([text("telegram_dm_topic_schema_version"), text("3")])])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway._routes:_sql_in_window",
        sql_in_window
    ),
    code!(
        "persistence.sqlite.gateway._routes:_sql_freshest_of",
        sql_freshest_of
    ),
    code!(
        "persistence.sqlite.gateway._routes:_sql_session_last_active",
        sql_session_last_active
    ),
    code!(
        "persistence.sqlite.gateway._routes:route_fence_key",
        route_fence_key
    ),
    code!(
        "persistence.sqlite.gateway._routes:route_retired_sql",
        route_retired_sql
    ),
    code!(
        "persistence.sqlite.gateway._routes:route_retired_params",
        route_retired_params
    ),
    code!(
        "persistence.sqlite.gateway._routes:route_save_batches",
        route_save_batches
    ),
    code!(
        "persistence.sqlite.gateway._routes:route_retired_many_params",
        route_retired_many_params
    ),
    code!(
        "persistence.sqlite.gateway._routes:fence_shared_routes",
        fence_shared_routes
    ),
    code!(
        "persistence.sqlite.gateway._routes:_reclaim_expired",
        reclaim_expired
    ),
    code!(
        "persistence.sqlite.gateway._routes:apply_telegram_topic_migration",
        apply_telegram_topic_migration
    ),
    code!(
        "persistence.sqlite.gateway._routes:apply_telegram_topic_migration.<locals>._do",
        apply_telegram_topic_migration_do
    ),
];
