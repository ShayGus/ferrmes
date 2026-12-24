//! `persistence.sqlite.conversation._store.sql_common` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.sql_common:escape_like`
fn escape_like(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(&text_, "replace", Args::new([text("\\"), text("\\\\")]))
                            .await?,
                        "replace",
                        Args::new([text("%"), text("\\%")]),
                    )
                    .await?,
                "replace",
                Args::new([text("_"), text("\\_")]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_sql_ltrim_whitespace`
fn sql_ltrim_whitespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expression = locals.take("expression");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("LTRIM(");
            shown_1 += &shown(world, &expression, ' ', "").await?;
            shown_1.push_str(", ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.sql_common:_SQL_WHITESPACE")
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

/// `persistence.sqlite.conversation._store.sql_common:_sql_trim_whitespace`
fn sql_trim_whitespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expression = locals.take("expression");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("TRIM(");
            shown_1 += &shown(world, &expression, ' ', "").await?;
            shown_1.push_str(", ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.sql_common:_SQL_WHITESPACE")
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

/// `persistence.sqlite.conversation._store.sql_common:_sql_starts_with`
fn sql_starts_with(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expression = locals.take("expression");
        let prefixes = locals.take("prefixes");
        let trimmed = call(
            world,
            "persistence.sqlite.conversation._store.sql_common:_sql_ltrim_whitespace",
            Args::new([expression.clone()]),
        )
        .await?;
        op(world, Op::Add, &op(world, Op::Add, &text("("), &world.call(&text(" OR "), "join", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &prefixes).await?;
while let Some(thing_3) = each_2.next(world).await? {
let p = thing_3;
all_1.push({ let mut shown_4 = String::new();
shown_4.push_str("SUBSTR(");
shown_4 += &shown(world, &trimmed, ' ', "").await?;
shown_4.push_str(", 1, ");
shown_4 += &shown(world, &call(world, "builtins:len", Args::new([p.clone()])).await?, ' ', "").await?;
shown_4.push_str(") = ");
shown_4 += &shown(world, &call(world, "persistence.sqlite.conversation._store.sql_common:_sql_literal", Args::new([p.clone()])).await?, ' ', "").await?;
Val::from(shown_4) });
}
all_1 })])).await?).await?, &text(")")).await
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_sql_after_marker`
fn sql_after_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marker = locals.take("marker");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("SUBSTR(m.content, INSTR(m.content, ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sql_common:_sql_literal",
                    Args::new([marker.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(") + ");
            shown_1 += &shown(
                world,
                &call(world, "builtins:len", Args::new([marker.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_sql_preview_raw`
fn sql_preview_raw(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id_expr = locals.take("session_id_expr");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("COALESCE((SELECT ");
            shown_1 += &shown(
                world,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.sql_common:_PREVIEW_RAW_SELECT",
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1
                .push_str(" FROM messages m INDEXED BY idx_messages_session WHERE m.session_id = ");
            shown_1 += &shown(world, &session_id_expr, ' ', "").await?;
            shown_1.push_str(" AND m.role = 'user' AND m.content IS NOT NULL AND ");
            shown_1 += &shown(
                world,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.sql_common:_PREVIEW_ELIGIBLE_SQL",
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" ORDER BY m.timestamp, m.id LIMIT 1), '') AS _preview_raw");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_sql_in_window`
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
                    .look_up("persistence.sqlite.conversation._store.sql_common:_SQL_IN_WINDOW")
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

/// `persistence.sqlite.conversation._store.sql_common:_sql_freshest_of`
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
                    .look_up("persistence.sqlite.conversation._store.sql_common:_SQL_IN_WINDOW")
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
                    .look_up("persistence.sqlite.conversation._store.sql_common:_SQL_IN_WINDOW")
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
                    "persistence.sqlite.conversation._store.sql_common:_sql_in_window",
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

/// `persistence.sqlite.conversation._store.sql_common:_sql_session_last_active`
fn sql_session_last_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        call(
            world,
            "persistence.sqlite.conversation._store.sql_common:_sql_freshest_of",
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

/// `persistence.sqlite.conversation._store.sql_common:_sql_session_last_active_by_id`
fn sql_session_last_active_by_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id_expr = locals.take("session_id_expr");
        call(
            world,
            "persistence.sqlite.conversation._store.sql_common:_sql_freshest_of",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str(
                        "(SELECT last_activity_at FROM sessions _act_s WHERE _act_s.id = ",
                    );
                    shown_1 += &shown(world, &session_id_expr, ' ', "").await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                },
                session_id_expr.clone(),
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("(SELECT started_at FROM sessions _act_s WHERE _act_s.id = ");
                    shown_2 += &shown(world, &session_id_expr, ' ', "").await?;
                    shown_2.push_str(")");
                    Val::from(shown_2)
                },
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_placeholders`
fn placeholders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::new([
                                if world
                                    .is_instance(&items, &world.name("builtins:int")?)
                                    .await?
                                {
                                    items.clone()
                                } else {
                                    call(world, "builtins:len", Args::new([items.clone()])).await?
                                },
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.sql_common:launch_stub_filter_sql`
fn launch_stub_filter_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        if world.is_true(&world.call(&db, "_read_all", Args::new([text("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'session_admissions'")])).await?).await? {
return world.look_up("persistence.sqlite.conversation._store.sql_common:_NOT_A_LAUNCH_STUB_SQL").await;
}
        Ok(text("s.message_count > 0"))
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_source_match_clause`
fn source_match_clause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sources = locals.take("sources");
        let local_created_sources = locals.take("local_created_sources");
        let labels = call(
            world,
            "builtins:list",
            Args::new([{
                let first_1 = sources.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        if !world.is_true(&labels).await? {
            return Ok(Val::tuple([text(""), list(vec![])]));
        }
        let surfaces = call(
            world,
            "builtins:list",
            Args::new([{
                let first_2 = local_created_sources.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::tuple([])
                }
            }]),
        )
        .await?;
        if !world.is_true(&surfaces).await? {
            return Ok(Val::tuple([
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("s.source IN (");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.sql_common:_placeholders",
                            Args::new([labels.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(")");
                    Val::from(shown_3)
                },
                labels.clone(),
            ]));
        }
        let non_local = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &labels).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let item_ = thing_6;
                if !(!equal(world, &item_, &text("local")).await?) {
                    continue;
                }
                all_4.push(item_.clone());
            }
            all_4
        });
        let local_sql = {
            let mut shown_7 = String::new();
            shown_7.push_str("(s.source = 'local' AND s.created_source IN (");
            shown_7 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.sql_common:_placeholders",
                    Args::new([surfaces.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str("))");
            Val::from(shown_7)
        };
        if !world.is_true(&non_local).await? {
            return Ok(Val::tuple([
                local_sql.clone(),
                call(world, "builtins:list", Args::new([surfaces.clone()])).await?,
            ]));
        }
        Ok(Val::tuple([
            {
                let mut shown_8 = String::new();
                shown_8.push_str("(s.source IN (");
                shown_8 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.sql_common:_placeholders",
                        Args::new([non_local.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_8.push_str(") OR ");
                shown_8 += &shown(world, &local_sql, ' ', "").await?;
                shown_8.push_str(")");
                Val::from(shown_8)
            },
            list({
                let mut all_9 = Vec::new();
                all_9.extend(world.items(&non_local).await?);
                all_9.extend(world.items(&surfaces).await?);
                all_9
            }),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_id_chunks`
fn id_chunks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut ids = locals.take("ids");
        let size = locals.take("size");
        ids = call(world, "builtins:list", Args::new([ids.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([ids.clone()])).await?,
                    size.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let start = thing_2;
            locals
                .give(
                    item(
                        world,
                        &ids,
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
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_in_one_read`
fn in_one_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let read = locals.shared("read");
        let run = world.closure(
            "persistence.sqlite.conversation._store.sql_common:_in_one_read.<locals>.run",
            &[],
            in_one_read_run,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[("read", &read)],
        );
        world
            .call(&holder, "_read_retrying_ioerr", Args::new([run.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_in_one_read.<locals>.run`
fn in_one_read_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let read = locals.shared("read");
        let began = Val::Bool(
            !(world
                .is_true(&world.get(&conn, "in_transaction").await?)
                .await?),
        );
        if world.is_true(&began).await? {
            world
                .call(&conn, "execute", Args::new([text("BEGIN")]))
                .await?;
        }
        let done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&read.get(), "__call__", Args::new([conn.clone()]))
                    .await?,
            ));
        })
        .await;
        block(async {
            if world.is_true(&began).await?
                && world
                    .is_true(&world.get(&conn, "in_transaction").await?)
                    .await?
            {
                world
                    .call(&conn, "execute", Args::new([text("ROLLBACK")]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.sql_common:_not_pinned_sql`
fn not_pinned_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("COALESCE(");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".pinned, 0) = 0 AND ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".id NOT IN (");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.sql_common:_PINNED_TAIL_SQL")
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

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.sql_common:escape_like",
        escape_like
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_sql_ltrim_whitespace",
        sql_ltrim_whitespace
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_sql_trim_whitespace",
        sql_trim_whitespace
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_sql_starts_with",
        sql_starts_with
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_sql_after_marker",
        sql_after_marker
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_sql_preview_raw",
        sql_preview_raw
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_sql_in_window",
        sql_in_window
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_sql_freshest_of",
        sql_freshest_of
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_sql_session_last_active",
        sql_session_last_active
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_sql_session_last_active_by_id",
        sql_session_last_active_by_id
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_placeholders",
        placeholders
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:launch_stub_filter_sql",
        launch_stub_filter_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_source_match_clause",
        source_match_clause
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_id_chunks",
        id_chunks
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_in_one_read",
        in_one_read
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_in_one_read.<locals>.run",
        in_one_read_run
    ),
    code!(
        "persistence.sqlite.conversation._store.sql_common:_not_pinned_sql",
        not_pinned_sql
    ),
];
