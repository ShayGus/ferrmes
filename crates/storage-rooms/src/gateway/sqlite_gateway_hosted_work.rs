//! `persistence.sqlite.gateway._hosted_work` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway._hosted_work:row_size_sql`
fn row_size_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        let prefix = locals.take("prefix");
        op(
            world,
            Op::Add,
            &text("20+"),
            &world
                .call(
                    &text("+"),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.gateway._hosted_work:retained_fields",
                                Args::new([table.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let k = thing_3;
                            all_1.push({
                                let mut shown_4 = String::new();
                                shown_4.push_str("COALESCE(length(CAST(");
                                shown_4 += &shown(world, &prefix, ' ', "").await?;
                                shown_4 += &shown(world, &k, ' ', "").await?;
                                shown_4.push_str(" AS BLOB)),0)");
                                Val::from(shown_4)
                            });
                        }
                        all_1
                    })]),
                )
                .await?,
        )
        .await
    })
}

/// `persistence.sqlite.gateway._hosted_work:usage_sql`
fn usage_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tables = locals.take("tables");
        Ok(Val::tuple([
            world
                .call(
                    &text(" + "),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &tables).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let t = thing_3;
                            all_1.push({
                                let mut shown_4 = String::new();
                                shown_4.push_str("(SELECT COALESCE(SUM(");
                                shown_4 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "persistence.sqlite.gateway._hosted_work:row_size_sql",
                                        Args::new([t.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_4.push_str("),0) FROM ");
                                shown_4 += &shown(world, &t, ' ', "").await?;
                                shown_4.push_str(")");
                                Val::from(shown_4)
                            });
                        }
                        all_1
                    })]),
                )
                .await?,
            world
                .call(
                    &text(" + "),
                    "join",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &tables).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let t = thing_7;
                            all_5.push({
                                let mut shown_8 = String::new();
                                shown_8.push_str("(SELECT COUNT(*) FROM ");
                                shown_8 += &shown(world, &t, ' ', "").await?;
                                shown_8.push_str(")");
                                Val::from(shown_8)
                            });
                        }
                        all_5
                    })]),
                )
                .await?,
        ]))
    })
}

/// `persistence.sqlite.gateway._hosted_work:initialize`
fn initialize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world
            .call(
                &conn,
                "execute",
                Args::new([text("SAVEPOINT work_record_initialize")]),
            )
            .await?;
        let mut done_1 = block(async {
            call(
                world,
                "persistence.sqlite.gateway._hosted_work:_initialize_locked",
                Args::new([conn.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("ROLLBACK TO work_record_initialize")]),
                        )
                        .await?;
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("RELEASE work_record_initialize")]),
                        )
                        .await?;
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text("RELEASE work_record_initialize")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_work:_initialize_locked`
fn initialize_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let tables = Val::tuple([world
            .look_up("persistence.sqlite.gateway._hosted_work:SOURCE_TABLE")
            .await?]);
        world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("CREATE TABLE IF NOT EXISTS ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_work:INVALID_TABLE").await?, ' ', "").await?;
shown_1.push_str(" (\n        evidence_id INTEGER PRIMARY KEY, source_table TEXT NOT NULL,\n        room_id TEXT NOT NULL, revision INTEGER NOT NULL, digest TEXT NOT NULL, record_json TEXT NOT NULL,\n        target_install_id TEXT, route_generation TEXT, status TEXT,\n        disposition TEXT NOT NULL CHECK(disposition='invalid'))");
Val::from(shown_1) }])).await?;
        let mut row = Val::None;
        let mut fields = Val::None;
        let mut values = Val::None;
        let mut producer = Val::None;
        let mut epoch = Val::None;
        let mut disposition = Val::None;
        let mut record = Val::None;
        let mut trigger = Val::None;
        let mut each_2 = Each::of(world, &tables).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let table = thing_3;
            let columns = set(world, {
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("PRAGMA table_info(");
                                shown_7 += &shown(world, &table, ' ', "").await?;
                                shown_7.push_str(")");
                                Val::from(shown_7)
                            }]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let r = thing_6;
                    all_4.push(item(world, &r, &text("name")).await?);
                }
                all_4
            })
            .await?;
            let legacy = {
                let first_8 = call(world, "builtins:bool", Args::new([columns.clone()])).await?;
                if world.is_true(&first_8).await? {
                    Val::Bool(!contains(world, &columns, &text("producer_gateway_id")).await?)
                } else {
                    first_8
                }
            };
            let rows = if world.is_true(&legacy).await? {
                world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([{
                                    let mut shown_9 = String::new();
                                    shown_9.push_str("SELECT * FROM ");
                                    shown_9 += &shown(world, &table, ' ', "").await?;
                                    Val::from(shown_9)
                                }]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?
            } else {
                list(vec![])
            };
            let triggers = if world.is_true(&legacy).await? {
                world.call(&world.call(&conn, "execute", Args::new([text("SELECT sql FROM sqlite_master WHERE type='trigger' AND tbl_name=?"), Val::tuple([table.clone()])])).await?, "fetchall", Args::default()).await?
            } else {
                list(vec![])
            };
            if world.is_true(&legacy).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("DROP TABLE ");
                            shown_10 += &shown(world, &table, ' ', "").await?;
                            Val::from(shown_10)
                        }]),
                    )
                    .await?;
            }
            world.call(&conn, "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("CREATE TABLE IF NOT EXISTS ");
shown_11 += &shown(world, &table, ' ', "").await?;
shown_11.push_str(" (\n            room_id TEXT NOT NULL, revision INTEGER NOT NULL, digest TEXT NOT NULL, record_json TEXT NOT NULL,\n            producer_gateway_id TEXT NOT NULL, producer_epoch INTEGER NOT NULL,\n            disposition TEXT NOT NULL CHECK(disposition IN ('current','superseded_authority','historical','invalid')),\n            PRIMARY KEY(room_id,producer_gateway_id,producer_epoch),\n            FOREIGN KEY(room_id) REFERENCES hosted_rooms(room_id) ON DELETE CASCADE)");
Val::from(shown_11) }])).await?;
            let mut each_12 = Each::of(world, &rows).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                row = thing_13;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([
                                            text("SELECT 1 FROM hosted_rooms WHERE room_id=?"),
                                            Val::tuple(
                                                [item(world, &row, &text("room_id")).await?],
                                            ),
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
                    fields = list(vec![
                        text("source_table"),
                        text("room_id"),
                        text("revision"),
                        text("digest"),
                        text("record_json"),
                        text("disposition"),
                    ]);
                    values = list(vec![
                        table.clone(),
                        item(world, &row, &text("room_id")).await?,
                        item(world, &row, &text("revision")).await?,
                        item(world, &row, &text("digest")).await?,
                        item(world, &row, &text("record_json")).await?,
                        text("invalid"),
                    ]);
                    world.call(&conn, "execute", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("INSERT INTO ");
shown_14 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_work:INVALID_TABLE").await?, ' ', "").await?;
shown_14.push_str(" (");
shown_14 += &shown(world, &world.call(&text(","), "join", Args::new([fields.clone()])).await?, ' ', "").await?;
shown_14.push_str(") VALUES (");
shown_14 += &shown(world, &world.call(&text(","), "join", Args::new([list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &fields).await?;
while let Some(thing_17) = each_16.next(world).await? {
let _unused = thing_17;
all_15.push(text("?"));
}
all_15 })])).await?, ' ', "").await?;
shown_14.push_str(")");
Val::from(shown_14) }, values.clone()])).await?;
                    continue;
                }
                let [part_18, part_19, part_20] =
                    unpack(world, &Val::tuple([text(""), Val::Int(0), text("invalid")])).await?;
                producer = part_18;
                epoch = part_19;
                disposition = part_20;
                let mut done_21 = block(async {
                    record = call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:validate",
                        Args::new([call(
                            world,
                            "json:loads",
                            Args::new([item(world, &row, &text("record_json")).await?]),
                        )
                        .await?]),
                    )
                    .await?;
                    if (!equal(
                        world,
                        &item(world, &record, &text("version")).await?,
                        &Val::Int(1),
                    )
                    .await?)
                        || (!equal(
                            world,
                            &item(world, &record, &text("room_id")).await?,
                            &item(world, &row, &text("room_id")).await?,
                        )
                        .await?)
                        || (!equal(
                            world,
                            &item(world, &record, &text("revision")).await?,
                            &item(world, &row, &text("revision")).await?,
                        )
                        .await?)
                        || (!equal(
                            world,
                            &item(world, &record, &text("digest")).await?,
                            &item(world, &row, &text("digest")).await?,
                        )
                        .await?)
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.gateway._hosted_work:WorkRecordError",
                                Args::new([text("legacy work scope conflicts")]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    let [part_22, part_23, part_24] = unpack(
                        world,
                        &Val::tuple([
                            item(world, &record, &text("home_install_id")).await?,
                            Val::Int(1),
                            text("current"),
                        ]),
                    )
                    .await?;
                    producer = part_22;
                    epoch = part_23;
                    disposition = part_24;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_25) = &done_21 {
                    let error_25 = error_25.clone();
                    if takes(
                        world,
                        &error_25,
                        &Val::tuple([
                            world.name("builtins:ValueError")?,
                            world.name("builtins:TypeError")?,
                            world.name("builtins:KeyError")?,
                        ]),
                    )
                    .await?
                    {
                        done_21 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_21?;
                fields = list(vec![
                    text("room_id"),
                    text("revision"),
                    text("digest"),
                    text("record_json"),
                    text("producer_gateway_id"),
                    text("producer_epoch"),
                    text("disposition"),
                ]);
                values = op(
                    world,
                    Op::Add,
                    &list({
                        let mut all_26 = Vec::new();
                        let mut each_27 = Each::of(
                            world,
                            &item(
                                world,
                                &fields,
                                &slice(world, Val::None, Val::Int(4), Val::None).await?,
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_28) = each_27.next(world).await? {
                            let k = thing_28;
                            all_26.push(item(world, &row, &k).await?);
                        }
                        all_26
                    }),
                    &list(vec![producer.clone(), epoch.clone(), disposition.clone()]),
                )
                .await?;
                put_item(
                    world,
                    &values,
                    &Val::Int(6),
                    call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:scope_disposition",
                        Args::new([
                            conn.clone(),
                            call(
                                world,
                                "builtins:dict",
                                Args::new([call(
                                    world,
                                    "builtins:zip",
                                    Args::new([fields.clone(), values.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_29 = String::new();
                                shown_29.push_str("INSERT INTO ");
                                shown_29 += &shown(world, &table, ' ', "").await?;
                                shown_29.push_str(" (");
                                shown_29 += &shown(
                                    world,
                                    &world
                                        .call(&text(","), "join", Args::new([fields.clone()]))
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_29.push_str(") VALUES (");
                                shown_29 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &text(","),
                                            "join",
                                            Args::new([list({
                                                let mut all_30 = Vec::new();
                                                let mut each_31 = Each::of(world, &fields).await?;
                                                while let Some(thing_32) =
                                                    each_31.next(world).await?
                                                {
                                                    let _unused = thing_32;
                                                    all_30.push(text("?"));
                                                }
                                                all_30
                                            })]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_29.push_str(")");
                                Val::from(shown_29)
                            },
                            values.clone(),
                        ]),
                    )
                    .await?;
            }
            let mut each_33 = Each::of(world, &triggers).await?;
            while let Some(thing_34) = each_33.next(world).await? {
                trigger = thing_34;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([item(world, &trigger, &Val::Int(0)).await?]),
                    )
                    .await?;
            }
        }
        call(
            world,
            "persistence.sqlite.gateway._hosted_work:_guards",
            Args::new([conn.clone(), tables.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway._hosted_work:_invalid_guards",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_work:scope_disposition`
fn scope_disposition(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        if !equal(
            world,
            &item(world, &row, &text("disposition")).await?,
            &text("current"),
        )
        .await?
        {
            return item(world, &row, &text("disposition")).await;
        }
        let current = world.call(&world.call(&conn, "execute", Args::new([text("SELECT authority_gateway_id,authority_epoch FROM hosted_rooms WHERE room_id=?"), Val::tuple([item(world, &row, &text("room_id")).await?])])).await?, "fetchone", Args::default()).await?;
        if current.is_none()
            || (equal(
                world,
                &call(world, "builtins:tuple", Args::new([current.clone()])).await?,
                &Val::tuple([
                    item(world, &row, &text("producer_gateway_id")).await?,
                    item(world, &row, &text("producer_epoch")).await?,
                ]),
            )
            .await?)
        {
            return Ok(text("current"));
        }
        Ok(text("historical"))
    })
}

/// `persistence.sqlite.gateway._hosted_work:_guards`
fn guards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let tables = locals.take("tables");
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway._hosted_work:usage_sql",
                Args::new([Val::tuple({
                    let mut all_1 = Vec::new();
                    all_1.extend(world.items(&tables).await?);
                    all_1.push(
                        world
                            .look_up("persistence.sqlite.gateway._hosted_work:INVALID_TABLE")
                            .await?,
                    );
                    all_1
                })]),
            )
            .await?,
        )
        .await?;
        let total = part_2;
        let count = part_3;
        let mut operation = Val::None;
        let mut key = Val::None;
        let mut old_size = Val::None;
        let mut new_size = Val::None;
        let mut old_count = Val::None;
        let mut each_4 = Each::of(world, &tables).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let table = thing_5;
            let mut each_6 = Each::of(world, &Val::tuple([text("INSERT"), text("UPDATE")])).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                operation = thing_7;
                key = text(
                    "room_id=NEW.room_id AND producer_gateway_id=NEW.producer_gateway_id AND producer_epoch=NEW.producer_epoch",
                );
                old_size = if equal(world, &operation, &text("INSERT")).await? {
                    {
                        let mut shown_8 = String::new();
                        shown_8.push_str("COALESCE((SELECT ");
                        shown_8 += &shown(
                            world,
                            &call(
                                world,
                                "persistence.sqlite.gateway._hosted_work:row_size_sql",
                                Args::new([table.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_8.push_str(" FROM ");
                        shown_8 += &shown(world, &table, ' ', "").await?;
                        shown_8.push_str(" WHERE ");
                        shown_8 += &shown(world, &key, ' ', "").await?;
                        shown_8.push_str("),0)");
                        Val::from(shown_8)
                    }
                } else {
                    call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:row_size_sql",
                        Args::new([table.clone(), text("OLD.")]),
                    )
                    .await?
                };
                new_size = call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:row_size_sql",
                    Args::new([table.clone(), text("NEW.")]),
                )
                .await?;
                old_count = if equal(world, &operation, &text("INSERT")).await? {
                    {
                        let mut shown_9 = String::new();
                        shown_9.push_str("(SELECT COUNT(*) FROM ");
                        shown_9 += &shown(world, &table, ' ', "").await?;
                        shown_9.push_str(" WHERE ");
                        shown_9 += &shown(world, &key, ' ', "").await?;
                        shown_9.push_str(")");
                        Val::from(shown_9)
                    }
                } else {
                    text("1")
                };
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("DROP TRIGGER IF EXISTS trg_");
                            shown_10 += &shown(world, &table, ' ', "").await?;
                            shown_10.push_str("_budget_v2_");
                            shown_10 += &shown(
                                world,
                                &world.call(&operation, "lower", Args::default()).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_10)
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_11 = String::new();
                            shown_11.push_str("DROP TRIGGER IF EXISTS trg_");
                            shown_11 += &shown(world, &table, ' ', "").await?;
                            shown_11.push_str("_budget_v3_");
                            shown_11 += &shown(
                                world,
                                &world.call(&operation, "lower", Args::default()).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_11)
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_12 = String::new();
                            shown_12.push_str("DROP TRIGGER IF EXISTS trg_");
                            shown_12 += &shown(world, &table, ' ', "").await?;
                            shown_12.push_str("_budget_v4_");
                            shown_12 += &shown(
                                world,
                                &world.call(&operation, "lower", Args::default()).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_12)
                        }]),
                    )
                    .await?;
                world.call(&conn, "execute", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("CREATE TRIGGER trg_");
shown_13 += &shown(world, &table, ' ', "").await?;
shown_13.push_str("_budget_v4_");
shown_13 += &shown(world, &world.call(&operation, "lower", Args::default()).await?, ' ', "").await?;
shown_13.push_str("\n                BEFORE ");
shown_13 += &shown(world, &operation, ' ', "").await?;
shown_13.push_str(" ON ");
shown_13 += &shown(world, &table, ' ', "").await?;
shown_13.push_str(" WHEN (\n                    ((");
shown_13 += &shown(world, &new_size, ' ', "").await?;
shown_13.push_str(")>(");
shown_13 += &shown(world, &old_size, ' ', "").await?;
shown_13.push_str(") AND (");
shown_13 += &shown(world, &total, ' ', "").await?;
shown_13.push_str(")-(");
shown_13 += &shown(world, &old_size, ' ', "").await?;
shown_13.push_str(")+(");
shown_13 += &shown(world, &new_size, ' ', "").await?;
shown_13.push_str(")>");
shown_13 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_work:MAX_STORE_BYTES").await?, ' ', "").await?;
shown_13.push_str(")\n                    OR (");
shown_13 += &shown(world, &old_count, ' ', "").await?;
shown_13.push_str("=0 AND (");
shown_13 += &shown(world, &total, ' ', "").await?;
shown_13.push_str(">");
shown_13 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_work:MAX_STORE_BYTES").await?, ' ', "").await?;
shown_13.push_str(" OR ");
shown_13 += &shown(world, &count, ' ', "").await?;
shown_13.push_str("+1>");
shown_13 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_work:MAX_STORE_ROWS").await?, ' ', "").await?;
shown_13.push_str(")))\n                BEGIN SELECT RAISE(ABORT, 'work record storage is full'); END");
Val::from(shown_13) }])).await?;
            }
            world.call(&conn, "execute", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("CREATE TRIGGER IF NOT EXISTS trg_");
shown_14 += &shown(world, &table, ' ', "").await?;
shown_14.push_str("_immutable_v2\n            BEFORE UPDATE ON ");
shown_14 += &shown(world, &table, ' ', "").await?;
shown_14.push_str(" WHEN\n                NEW.room_id!=OLD.room_id OR NEW.producer_gateway_id!=OLD.producer_gateway_id\n                OR NEW.producer_epoch!=OLD.producer_epoch\n                OR (OLD.disposition!='current' AND (NEW.record_json!=OLD.record_json OR NEW.revision!=OLD.revision\n                    OR NEW.digest!=OLD.digest OR NEW.disposition!=OLD.disposition))\n            BEGIN SELECT RAISE(ABORT, 'historical work record is immutable'); END");
Val::from(shown_14) }])).await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_15 = String::new();
shown_15.push_str("CREATE TRIGGER IF NOT EXISTS trg_");
shown_15 += &shown(world, &table, ' ', "").await?;
shown_15.push_str("_delete_v2 BEFORE DELETE ON ");
shown_15 += &shown(world, &table, ' ', "").await?;
shown_15.push_str("\n            WHEN OLD.disposition!='current' AND EXISTS (SELECT 1 FROM hosted_rooms\n                WHERE room_id=OLD.room_id AND disbanded_at IS NULL)\n            BEGIN SELECT RAISE(ABORT, 'historical work record is immutable'); END");
Val::from(shown_15) }])).await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_16 = String::new();
shown_16.push_str("CREATE TRIGGER IF NOT EXISTS trg_");
shown_16 += &shown(world, &table, ' ', "").await?;
shown_16.push_str("_replace_v2\n            BEFORE INSERT ON ");
shown_16 += &shown(world, &table, ' ', "").await?;
shown_16.push_str(" WHEN EXISTS (SELECT 1 FROM ");
shown_16 += &shown(world, &table, ' ', "").await?;
shown_16.push_str(" p WHERE p.room_id=NEW.room_id\n                AND p.producer_gateway_id=NEW.producer_gateway_id AND p.producer_epoch=NEW.producer_epoch\n                AND p.disposition!='current')\n            BEGIN SELECT RAISE(ABORT, 'historical work record is immutable'); END");
Val::from(shown_16) }])).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "DROP TRIGGER IF EXISTS trg_work_authority_transition_v2",
                )]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_17 = String::new();
shown_17.push_str("CREATE TRIGGER IF NOT EXISTS trg_work_authority_transition_v3\n        AFTER UPDATE OF authority_gateway_id,authority_epoch ON hosted_rooms BEGIN\n        UPDATE ");
shown_17 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_work:SOURCE_TABLE").await?, ' ', "").await?;
shown_17.push_str(" SET disposition='historical' WHERE room_id=NEW.room_id AND disposition='current'\n            AND (producer_gateway_id!=NEW.authority_gateway_id OR producer_epoch!=NEW.authority_epoch);\n        END");
Val::from(shown_17) }])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_work:validate_stored_locked`
fn validate_stored_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let row = locals.take("row");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:validate_stored",
                    Args::new([row.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world
                    .look_up("persistence.sqlite.gateway._hosted_work:InvalidStoredWorkRecord")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    if equal(
                        world,
                        &item(world, &row, &text("disposition")).await?,
                        &text("current"),
                    )
                    .await?
                    {
                        let fields = call(
                            world,
                            "builtins:list",
                            Args::new([world.call(&row, "keys", Args::default()).await?]),
                        )
                        .await?;
                        let where_ = world
                            .call(
                                &text(" AND "),
                                "join",
                                Args::new([list({
                                    let mut all_3 = Vec::new();
                                    let mut each_4 = Each::of(world, &fields).await?;
                                    while let Some(thing_5) = each_4.next(world).await? {
                                        let k = thing_5;
                                        all_3.push({
                                            let mut shown_6 = String::new();
                                            shown_6.push_str("\"");
                                            shown_6 += &shown(world, &k, ' ', "").await?;
                                            shown_6.push_str("\" IS ?");
                                            Val::from(shown_6)
                                        });
                                    }
                                    all_3
                                })]),
                            )
                            .await?;
                        world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SAVEPOINT work_record_invalidate")]),
                            )
                            .await?;
                        let mut done_7 = block(async {
                            world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        {
                                            let mut shown_8 = String::new();
                                            shown_8.push_str("UPDATE ");
                                            shown_8 += &shown(world, &table, ' ', "").await?;
                                            shown_8.push_str(" SET disposition='invalid' WHERE ");
                                            shown_8 += &shown(world, &where_, ' ', "").await?;
                                            Val::from(shown_8)
                                        },
                                        list({
                                            let mut all_9 = Vec::new();
                                            let mut each_10 = Each::of(world, &fields).await?;
                                            while let Some(thing_11) = each_10.next(world).await? {
                                                let k = thing_11;
                                                all_9.push(item(world, &row, &k).await?);
                                            }
                                            all_9
                                        }),
                                    ]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_12) = &done_7 {
                            let error_12 = error_12.clone();
                            if takes(world, &error_12, &world.name("builtins:BaseException")?)
                                .await?
                            {
                                done_7 = block(async {
                                    world
                                        .call(
                                            &conn,
                                            "execute",
                                            Args::new([text("ROLLBACK TO work_record_invalidate")]),
                                        )
                                        .await?;
                                    world
                                        .call(
                                            &conn,
                                            "execute",
                                            Args::new([text("RELEASE work_record_invalidate")]),
                                        )
                                        .await?;
                                    return Err(error_12.clone());
                                })
                                .await;
                            }
                        }
                        done_7?;
                        world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("RELEASE work_record_invalidate")]),
                            )
                            .await?;
                    }
                    return Err(error_2.clone());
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

/// `persistence.sqlite.gateway._hosted_work:save_locked`
fn save_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let record = locals.take("record");
        let data = call(
            world,
            "persistence.sqlite.gateway._hosted_work:encode",
            Args::new([record.clone()]),
        )
        .await?;
        let fields = list(vec![
            text("room_id"),
            text("producer_gateway_id"),
            text("producer_epoch"),
            text("revision"),
            text("digest"),
            text("record_json"),
            text("disposition"),
        ]);
        let values = list({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "persistence.sqlite.gateway._hosted_work:scope",
                            Args::new([record.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1.push(item(world, &record, &text("revision")).await?);
            all_1.push(item(world, &record, &text("digest")).await?);
            all_1.push(data.clone());
            all_1.push(text("current"));
            all_1
        });
        let keys = item(
            world,
            &fields,
            &slice(world, Val::None, Val::Int(3), Val::None).await?,
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway._hosted_work:_budget",
            Args::new([
                conn.clone(),
                table.clone(),
                call(
                    world,
                    "builtins:dict",
                    Args::new([call(
                        world,
                        "builtins:zip",
                        Args::new([fields.clone(), values.clone()]),
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let updates = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &fields).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let k = thing_4;
                        if !(!contains(world, &keys, &k).await?) {
                            continue;
                        }
                        all_2.push({
                            let mut shown_5 = String::new();
                            shown_5 += &shown(world, &k, ' ', "").await?;
                            shown_5.push_str("=excluded.");
                            shown_5 += &shown(world, &k, ' ', "").await?;
                            Val::from(shown_5)
                        });
                    }
                    all_2
                })]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str("INSERT INTO ");
                        shown_6 += &shown(world, &table, ' ', "").await?;
                        shown_6.push_str(" (");
                        shown_6 += &shown(
                            world,
                            &world
                                .call(&text(","), "join", Args::new([fields.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(") VALUES (");
                        shown_6 += &shown(
                            world,
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([list({
                                        let mut all_7 = Vec::new();
                                        let mut each_8 = Each::of(world, &fields).await?;
                                        while let Some(thing_9) = each_8.next(world).await? {
                                            let _unused = thing_9;
                                            all_7.push(text("?"));
                                        }
                                        all_7
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(") ON CONFLICT(");
                        shown_6 += &shown(
                            world,
                            &world
                                .call(&text(","), "join", Args::new([keys.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(") DO UPDATE SET ");
                        shown_6 += &shown(world, &updates, ' ', "").await?;
                        Val::from(shown_6)
                    },
                    values.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_work:_invalid_guards`
fn invalid_guards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("INSERT"), text("UPDATE"), text("DELETE")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let operation = thing_2;
            world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("CREATE TRIGGER IF NOT EXISTS trg_work_invalid_");
shown_3 += &shown(world, &world.call(&operation, "lower", Args::default()).await?, ' ', "").await?;
shown_3.push_str("\n            BEFORE ");
shown_3 += &shown(world, &operation, ' ', "").await?;
shown_3.push_str(" ON ");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_work:INVALID_TABLE").await?, ' ', "").await?;
shown_3.push_str("\n            BEGIN SELECT RAISE(ABORT, 'invalid work evidence is immutable'); END");
Val::from(shown_3) }])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_work:read_history_locked`
fn read_history_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let gateway_id = locals.take("gateway_id");
        let epoch = locals.take("epoch");
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT seq,authority_epoch,actor_json,payload_json FROM hosted_room_events\n           WHERE room_id=? AND kind IN ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_work:TRANSFER_KINDS").await?, ' ', "").await?;
shown_1.push_str(" ORDER BY seq LIMIT ?");
Val::from(shown_1) }, Val::tuple([room_id.clone(), world.look_up("persistence.sqlite.gateway._hosted_work:MAX_AUTHORITY_SPANS").await?])])).await?, "fetchall", Args::default()).await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([rows.clone()])).await?,
            &world
                .look_up("persistence.sqlite.gateway._hosted_work:MAX_AUTHORITY_SPANS")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:AuthorityHistoryError",
                    Args::new([text("authority history exceeds its bound")]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&rows).await? {
            if equal(world, &epoch, &Val::Int(1)).await? {
                return Ok(Val::None);
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:AuthorityHistoryError",
                    Args::new([text("current authority has no committed lineage")]),
                )
                .await?,
            )
            .await);
        }
        let first = call(
            world,
            "json:loads",
            Args::new([item(
                world,
                &item(world, &rows, &Val::Int(0)).await?,
                &text("payload_json"),
            )
            .await?]),
        )
        .await?;
        if world
            .is_instance(&first, &world.name("builtins:dict")?)
            .await?
            && (equal(
                world,
                &world
                    .call(&first, "get", Args::new([text("previous_gateway_id")]))
                    .await?,
                &text("legacy"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if !(world
            .is_instance(&first, &world.name("builtins:dict")?)
            .await?)
            || (!contains(world, &first, &text("previous_gateway_id")).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:AuthorityHistoryError",
                    Args::new([text("authority history has no previous owner")]),
                )
                .await?,
            )
            .await);
        }
        let history = list(vec![
            call(
                world,
                "persistence.sqlite.gateway._hosted_work:AuthoritySpan",
                Args::new([
                    call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:_gateway",
                        Args::new([item(world, &first, &text("previous_gateway_id")).await?]),
                    )
                    .await?,
                    Val::Int(1),
                    Val::Int(0),
                ]),
            )
            .await?,
        ]);
        let mut each_2 = Each::of(world, &rows).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let row = thing_3;
            let [part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &text("actor_json")).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &text("payload_json")).await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let actor = part_4;
            let payload = part_5;
            if (!equal(world, &actor, &{
                let new_6 = NewDict::default();
                new_6.put(text("kind"), text("system"));
                new_6.put(text("id"), text("authority-control"));
                new_6.done()
            })
            .await?)
                || !(world
                    .is_instance(&payload, &world.name("builtins:dict")?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:AuthorityHistoryError",
                        Args::new([text("authority claim provenance is invalid")]),
                    )
                    .await?,
                )
                .await);
            }
            let expected = op(
                world,
                Op::Add,
                &world
                    .get(&item(world, &history, &Val::Int(-1)).await?, "epoch")
                    .await?,
                &Val::Int(1),
            )
            .await?;
            if (!equal(
                world,
                &world
                    .call(&payload, "get", Args::new([text("previous_gateway_id")]))
                    .await?,
                &world
                    .get(&item(world, &history, &Val::Int(-1)).await?, "gateway_id")
                    .await?,
            )
            .await?)
                || (!is_same(
                    &call(
                        world,
                        "builtins:type",
                        Args::new([world
                            .call(&payload, "get", Args::new([text("authority_epoch")]))
                            .await?]),
                    )
                    .await?,
                    &world.name("builtins:int")?,
                ))
                || (!equal(
                    world,
                    &item(world, &payload, &text("authority_epoch")).await?,
                    &expected,
                )
                .await?)
                || (!equal(
                    world,
                    &item(world, &row, &text("authority_epoch")).await?,
                    &expected,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:AuthorityHistoryError",
                        Args::new([text("authority claim does not extend its predecessor")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &history,
                    "append",
                    Args::new([call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:AuthoritySpan",
                        Args::new([
                            call(
                                world,
                                "persistence.sqlite.gateway._hosted_work:_gateway",
                                Args::new([world
                                    .call(
                                        &payload,
                                        "get",
                                        Args::new([text("authority_gateway_id")]),
                                    )
                                    .await?]),
                            )
                            .await?,
                            expected.clone(),
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &row, &text("seq")).await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        let result = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &history).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let span = thing_9;
                all_7.push(world.call(&span, "as_mapping", Args::default()).await?);
            }
            all_7
        });
        call(
            world,
            "persistence.sqlite.gateway._hosted_work:validate_history",
            Args::new([result.clone()])
                .with("gateway_id", gateway_id.clone())
                .with("epoch", epoch.clone()),
        )
        .await?;
        Ok(result.clone())
    })
}

/// `persistence.sqlite.gateway._hosted_work:source_prefix_locked`
fn source_prefix_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let authority = locals.take("authority");
        let seq = locals.take("seq");
        let history = call(
            world,
            "persistence.sqlite.gateway._hosted_work:read_history_locked",
            Args::new([conn.clone(), room_id.clone()])
                .with(
                    "gateway_id",
                    item(world, &authority, &text("gateway_id")).await?,
                )
                .with("epoch", item(world, &authority, &text("epoch")).await?),
        )
        .await?;
        if history.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:WorkRecordPrefixError",
                    Args::new([text("successor work evidence has no verified lineage")]),
                )
                .await?,
            )
            .await);
        }
        let spans = call(
            world,
            "persistence.sqlite.gateway._hosted_work:validate_history",
            Args::new([history.clone()])
                .with(
                    "gateway_id",
                    item(world, &authority, &text("gateway_id")).await?,
                )
                .with("epoch", item(world, &authority, &text("epoch")).await?),
        )
        .await?;
        let mut count = Val::Int(0);
        let mut each_1 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT seq,authority_epoch,actor_json,kind FROM hosted_room_events WHERE room_id=? AND seq<=? ORDER BY seq"), Val::tuple([room_id.clone(), seq.clone()])])).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let event = thing_2;
            count = change(world, Op::Add, &count, &Val::Int(1)).await?;
            let span = call(
                world,
                "persistence.sqlite.gateway._hosted_work:at_sequence",
                Args::new([spans.clone(), count.clone()]),
            )
            .await?;
            let actor = call(
                world,
                "json:loads",
                Args::new([item(world, &event, &text("actor_json")).await?]),
            )
            .await?;
            let boundary = Val::Bool(
                (ordered(
                    world,
                    &world.get(&span, "epoch").await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                    && (equal(world, &count, &world.get(&span, "from_seq").await?).await?),
            );
            if (!equal(world, &item(world, &event, &text("seq")).await?, &count).await?)
                || (!equal(
                    world,
                    &item(world, &event, &text("authority_epoch")).await?,
                    &world.get(&span, "epoch").await?,
                )
                .await?)
                || ((equal(
                    world,
                    &world.call(&actor, "get", Args::new([text("kind")])).await?,
                    &text("gateway"),
                )
                .await?)
                    && (!equal(
                        world,
                        &world.call(&actor, "get", Args::new([text("id")])).await?,
                        &world.get(&span, "gateway_id").await?,
                    )
                    .await?))
                || (!equal(
                    world,
                    &Val::Bool(
                        contains(
                            world,
                            &world
                                .look_up("persistence.sqlite.gateway._hosted_work:TRANSFER_KINDS")
                                .await?,
                            &item(world, &event, &text("kind")).await?,
                        )
                        .await?,
                    ),
                    &boundary,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:WorkRecordPrefixError",
                        Args::new([text("work record history prefix is not verified")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !equal(world, &count, &seq).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:WorkRecordPrefixError",
                    Args::new([text("work record history prefix is unavailable")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            spans.clone(),
            call(
                world,
                "persistence.sqlite.gateway._hosted_work:digest",
                Args::new([history.clone()]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.gateway._hosted_work:_budget`
fn budget(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let proposed = locals.take("proposed");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway._hosted_work:usage_sql",
                Args::new([Val::tuple([
                    world
                        .look_up("persistence.sqlite.gateway._hosted_work:SOURCE_TABLE")
                        .await?,
                    world
                        .look_up("persistence.sqlite.gateway._hosted_work:INVALID_TABLE")
                        .await?,
                ])]),
            )
            .await?,
        )
        .await?;
        let total_sql = part_1;
        let count_sql = part_2;
        let [part_4, part_5] = unpack(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("SELECT ");
                                shown_3 += &shown(world, &total_sql, ' ', "").await?;
                                shown_3.push_str(", ");
                                shown_3 += &shown(world, &count_sql, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        let total = part_4;
        let count = part_5;
        let keys = list(vec![
            text("room_id"),
            text("producer_gateway_id"),
            text("producer_epoch"),
        ]);
        let where_ = world
            .call(
                &text(" AND "),
                "join",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &keys).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let k = thing_8;
                        all_6.push({
                            let mut shown_9 = String::new();
                            shown_9 += &shown(world, &k, ' ', "").await?;
                            shown_9.push_str("=?");
                            Val::from(shown_9)
                        });
                    }
                    all_6
                })]),
            )
            .await?;
        let old = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_10 = String::new();
                                shown_10.push_str("SELECT ");
                                shown_10 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "persistence.sqlite.gateway._hosted_work:row_size_sql",
                                        Args::new([table.clone()]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_10.push_str(" FROM ");
                                shown_10 += &shown(world, &table, ' ', "").await?;
                                shown_10.push_str(" WHERE ");
                                shown_10 += &shown(world, &where_, ' ', "").await?;
                                Val::from(shown_10)
                            },
                            list({
                                let mut all_11 = Vec::new();
                                let mut each_12 = Each::of(world, &keys).await?;
                                while let Some(thing_13) = each_12.next(world).await? {
                                    let k = thing_13;
                                    all_11.push(item(world, &proposed, &k).await?);
                                }
                                all_11
                            }),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let size = item(world, &world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_14 = String::new();
shown_14.push_str("SELECT ");
shown_14 += &shown(world, &call(world, "persistence.sqlite.gateway._hosted_work:row_size_sql", Args::new([table.clone()])).await?, ' ', "").await?;
shown_14.push_str(" FROM (SELECT ");
Val::from(shown_14) }, &world.call(&text(","), "join", Args::new([list({ let mut all_15 = Vec::new();
let mut each_16 = Each::of(world, &proposed).await?;
while let Some(thing_17) = each_16.next(world).await? {
let k = thing_17;
all_15.push({ let mut shown_18 = String::new();
shown_18.push_str("? AS ");
shown_18 += &shown(world, &k, ' ', "").await?;
Val::from(shown_18) });
}
all_15 })])).await?).await?, &text(")")).await?, call(world, "builtins:tuple", Args::new([world.call(&proposed, "values", Args::default()).await?])).await?])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?;
        if (ordered(
            world,
            &op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Sub,
                    &total,
                    &if world.is_true(&old).await? {
                        item(world, &old, &Val::Int(0)).await?
                    } else {
                        Val::Int(0)
                    },
                )
                .await?,
                &size,
            )
            .await?,
            &world
                .look_up("persistence.sqlite.gateway._hosted_work:MAX_STORE_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?)
            || (ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Sub,
                        &count,
                        &call(world, "builtins:bool", Args::new([old.clone()])).await?,
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
                &world
                    .look_up("persistence.sqlite.gateway._hosted_work:MAX_STORE_ROWS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:WorkRecordCapacityError",
                    Args::new([text("work record storage is full")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_work:history_anchor`
fn history_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let room_id = locals.take("room_id");
        let seq = locals.take("seq");
        if equal(world, &seq, &Val::Int(0)).await? {
            return call(
                world,
                "persistence.sqlite.gateway._hosted_work:digest",
                Args::new([list(vec![])]),
            )
            .await;
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT seq,event_id,kind,actor_json,authority_epoch,payload_json,created_at\n        FROM ");
shown_1 += &shown(world, &table, ' ', "").await?;
shown_1.push_str(" WHERE room_id=? AND seq=?");
Val::from(shown_1) }, Val::tuple([room_id.clone(), seq.clone()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:WorkRecordPrefixError",
                    Args::new([text("work record history prefix is unavailable")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.gateway._hosted_work:digest",
            Args::new([list(vec![
                item(world, &row, &text("seq")).await?,
                item(world, &row, &text("event_id")).await?,
                item(world, &row, &text("kind")).await?,
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("actor_json")).await?]),
                )
                .await?,
                item(world, &row, &text("authority_epoch")).await?,
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &row, &text("payload_json")).await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &text("created_at")).await?]),
                )
                .await?,
            ])]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway._hosted_work:_capture_tasks`
fn capture_tasks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:table_exists",
                    Args::new([conn.clone(), text("hosted_room_driver_tasks")]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([
                list(vec![]),
                list(vec![]),
                text("task_store_missing"),
            ]));
        }
        let mut published = text("");
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:table_exists",
                    Args::new([conn.clone(), text("hosted_room_policy_publications")]),
                )
                .await?,
            )
            .await?
        {
            published = text(
                "NOT EXISTS (SELECT 1 FROM hosted_room_policy_publications AS p\n            WHERE p.room_id=t.room_id AND p.task_id=t.task_id AND p.kind IN ('turn.settled','turn.failed','turn.cancelled'))",
            );
        }
        let task_filter = if world.is_true(&published).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" AND (status NOT IN ('settled','failed','cancelled') OR ");
                shown_1 += &shown(world, &published, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        let rows = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("SELECT task_id,thread_id,turn_id,source_event_seq,payload_json,payload_digest,\n        status,execution_generation,cancel_generation,settlement_id,cancel_id\n        FROM hosted_room_driver_tasks AS t WHERE room_id=?"), &task_filter).await?, &text(" ORDER BY task_id LIMIT ?")).await?, Val::tuple([room_id.clone(), op(world, Op::Add, &world.look_up("persistence.sqlite.gateway._hosted_work:MAX_TASKS").await?, &Val::Int(1)).await?])])).await?, "fetchall", Args::default()).await?;
        let receipts = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_5 = String::new();
shown_5.push_str("SELECT ");
shown_5 += &shown(world, &world.call(&text(","), "join", Args::new([call(world, "builtins:sorted", Args::new([world.look_up("persistence.sqlite.gateway._hosted_work:_RECEIPT_FIELDS").await?])).await?])).await?, ' ', "").await?;
shown_5.push_str(" FROM hosted_room_remote_runs AS t WHERE room_id=?");
Val::from(shown_5) }, &if world.is_true(&published).await? { { let mut shown_6 = String::new();
shown_6.push_str(" AND ");
shown_6 += &shown(world, &published, ' ', "").await?;
Val::from(shown_6) } } else { text("") }).await?, &text(" ORDER BY task_id,execution_generation,member_id LIMIT ?")).await?, Val::tuple([room_id.clone(), op(world, Op::Add, &world.look_up("persistence.sqlite.gateway._hosted_work:MAX_RECEIPTS").await?, &Val::Int(1)).await?])])).await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let row_2 = thing_4;
                all_2.push(call(world, "builtins:dict", Args::new([row_2.clone()])).await?);
            }
            all_2
        });
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([rows.clone()])).await?,
            &world
                .look_up("persistence.sqlite.gateway._hosted_work:MAX_TASKS")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?)
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([receipts.clone()])).await?,
                &world
                    .look_up("persistence.sqlite.gateway._hosted_work:MAX_RECEIPTS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Ok(Val::tuple([
                list(vec![]),
                list(vec![]),
                text("bounds_exceeded"),
            ]));
        }
        let tasks = list(vec![]);
        let mut payload = Val::None;
        let mut encoded = Val::None;
        let mut payload_digest = Val::None;
        let mut each_7 = Each::of(world, &rows).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let row = thing_8;
            let mut done_9 = block(async {
                let [part_10, part_11, part_12] = unpack(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:normalize_task_payload",
                        Args::new([call(
                            world,
                            "json:loads",
                            Args::new([item(world, &row, &text("payload_json")).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
                payload = part_10;
                encoded = part_11;
                payload_digest = part_12;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_9 {
                let error_13 = error_13.clone();
                if takes(
                    world,
                    &error_13,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world
                            .look_up("persistence.sqlite.gateway._hosted_work:DriverStateError")
                            .await?,
                    ]),
                )
                .await?
                {
                    done_9 = block(async {
                        return Ok(Flow::Return(Val::tuple([
                            list(vec![]),
                            list(vec![]),
                            text("unsupported_task"),
                        ])));
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            if (!equal(
                world,
                &payload_digest,
                &item(world, &row, &text("payload_digest")).await?,
            )
            .await?)
                || (!equal(
                    world,
                    &encoded,
                    &item(world, &row, &text("payload_json")).await?,
                )
                .await?)
                || (!equal(
                    world,
                    &item(world, &payload, &text("source_event_seq")).await?,
                    &item(world, &row, &text("source_event_seq")).await?,
                )
                .await?)
            {
                return Ok(Val::tuple([
                    list(vec![]),
                    list(vec![]),
                    text("unsupported_task"),
                ]));
            }
            world.call(&tasks, "append", Args::new([{ let new_14 = NewDict::default();
new_14.all(&{ let new_15 = NewDict::default();
let mut each_16 = Each::of(world, &op(world, Op::Sub, &world.look_up("persistence.sqlite.gateway._hosted_work:_TASK_FIELDS").await?, &set(world, vec![text("payload_sha256"), text("phase"), text("member_id"), text("profile")]).await?).await?).await?;
while let Some(thing_17) = each_16.next(world).await? {
let key = thing_17;
new_15.put(key.clone(), item(world, &row, &key).await?);
}
new_15.done() }, world).await?;
new_14.put(text("payload_sha256"), payload_digest.clone());
new_14.put(text("phase"), item(world, &row, &text("status")).await?);
new_14.put(text("profile"), item(world, &payload, &text("target_profile")).await?);
new_14.put(text("member_id"), world.call(&payload, "get", Args::new([text("target_member_id"), item(world, &payload, &text("target_profile")).await?])).await?);
new_14.done() }])).await?;
        }
        Ok(Val::tuple([tasks.clone(), receipts.clone(), Val::None]))
    })
}

/// `persistence.sqlite.gateway._hosted_work:capture_transition_locked`
fn capture_transition_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let owner = world.call(&world.call(&conn, "execute", Args::new([text("SELECT authority_gateway_id FROM hosted_rooms WHERE room_id=? AND disbanded_at IS NULL"), Val::tuple([room_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if owner.is_none() {
            return Ok(Val::None);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([text("SAVEPOINT work_transition_capture")]),
            )
            .await?;
        let mut done_1 = block(async {
            call(
                world,
                "persistence.sqlite.gateway._hosted_work:capture_locked",
                Args::new([conn.clone()])
                    .with("room_id", room_id.clone())
                    .with("local_gateway_id", item(world, &owner, &Val::Int(0)).await?),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world
                    .look_up("persistence.sqlite.gateway._hosted_work:InvalidStoredWorkRecord")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.gateway._hosted_work:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Hosted work evidence invalid for room %s"),
                                room_id.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world
                        .look_up("persistence.sqlite.gateway._hosted_work:WorkRecordError")
                        .await?,
                    world.look_up("sqlite3:Error").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("ROLLBACK TO work_transition_capture")]),
                        )
                        .await?;
                    world
                        .call(
                            &world
                                .look_up("persistence.sqlite.gateway._hosted_work:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Hosted work evidence unavailable for room %s"),
                                room_id.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([text("RELEASE work_transition_capture")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_work:capture_locked`
fn capture_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let local_gateway_id = locals.take("local_gateway_id");
        let through_seq = locals.take("through_seq");
        call(
            world,
            "persistence.sqlite.gateway._hosted_work:initialize",
            Args::new([conn.clone()]),
        )
        .await?;
        let room = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM hosted_rooms WHERE room_id=?"),
                            Val::tuple([room_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if room.is_none()
            || (!equal(
                world,
                &item(world, &room, &text("authority_gateway_id")).await?,
                &local_gateway_id,
            )
            .await?)
            || (!item(world, &room, &text("disbanded_at")).await?.is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:WorkRecordError",
                    Args::new([text("work record source is unavailable")]),
                )
                .await?,
            )
            .await);
        }
        let seq = op(
            world,
            Op::Sub,
            &item(world, &room, &text("next_seq")).await?,
            &Val::Int(1),
        )
        .await?;
        if !through_seq.is_none()
            && (ordered(world, &seq, &through_seq, std::cmp::Ordering::is_gt).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:WorkRecordPrefixError",
                    Args::new([text("history delivery must precede work records")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway._hosted_work:_capture_tasks",
                Args::new([conn.clone(), room_id.clone()]),
            )
            .await?,
        )
        .await?;
        let tasks = part_1;
        let receipts = part_2;
        let reason = part_3;
        let fence = Val::None;
        let stop = world.call(&world.call(&conn, "execute", Args::new([text("SELECT seq,payload_json FROM hosted_room_events\n        WHERE room_id=? AND kind='room.stop_requested' ORDER BY seq DESC LIMIT 1"), Val::tuple([room_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let content = {
            let new_4 = NewDict::default();
            new_4.put(
                text("version"),
                if equal(
                    world,
                    &item(world, &room, &text("authority_epoch")).await?,
                    &Val::Int(1),
                )
                .await?
                {
                    Val::Int(1)
                } else {
                    Val::Int(2)
                },
            );
            new_4.put(text("room_id"), room_id.clone());
            new_4.put(text("home_install_id"), local_gateway_id.clone());
            new_4.put(text("authority"), {
                let new_5 = NewDict::default();
                new_5.put(text("gateway_id"), local_gateway_id.clone());
                new_5.put(
                    text("epoch"),
                    item(world, &room, &text("authority_epoch")).await?,
                );
                new_5.done()
            });
            new_4.put(
                text("roster_sha256"),
                call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:roster_digest",
                    Args::new([call(
                        world,
                        "json:loads",
                        Args::new([item(world, &room, &text("members_json")).await?]),
                    )
                    .await?]),
                )
                .await?,
            );
            new_4.put(text("history"), {
                let new_6 = NewDict::default();
                new_6.put(text("seq"), seq.clone());
                new_6.put(
                    text("event_sha256"),
                    call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:history_anchor",
                        Args::new([
                            conn.clone(),
                            text("hosted_room_events"),
                            room_id.clone(),
                            seq.clone(),
                        ]),
                    )
                    .await?,
                );
                new_6.done()
            });
            new_4.put(
                text("availability"),
                if world.is_true(&reason).await? {
                    text("unavailable")
                } else {
                    text("available")
                },
            );
            new_4.put(text("reason"), reason.clone());
            new_4.put(text("tasks"), tasks.clone());
            new_4.put(text("receipts"), receipts.clone());
            new_4.put(
                text("limitations"),
                world
                    .look_up("persistence.sqlite.gateway._hosted_work:LIMITATIONS")
                    .await?,
            );
            new_4.put(text("stop"), {
                let new_7 = NewDict::default();
                new_7.put(text("closing"), Val::Bool(!fence.is_none()));
                new_7.put(
                    text("revocation_complete"),
                    Val::Bool(
                        !fence.is_none() && (!item(world, &fence, &Val::Int(0)).await?.is_none()),
                    ),
                );
                new_7.put(
                    text("seq"),
                    if world.is_true(&stop).await? {
                        item(world, &stop, &text("seq")).await?
                    } else {
                        Val::Int(0)
                    },
                );
                new_7.put(
                    text("cancel_id"),
                    if world.is_true(&stop).await? {
                        world
                            .call(
                                &call(
                                    world,
                                    "json:loads",
                                    Args::new([item(world, &stop, &text("payload_json")).await?]),
                                )
                                .await?,
                                "get",
                                Args::new([text("cancel_id")]),
                            )
                            .await?
                    } else {
                        Val::None
                    },
                );
                new_7.done()
            });
            new_4.done()
        };
        let mut spans = Val::None;
        if equal(
            world,
            &item(world, &content, &text("version")).await?,
            &Val::Int(2),
        )
        .await?
        {
            let [part_8, part_9] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:source_prefix_locked",
                    Args::new([
                        conn.clone(),
                        room_id.clone(),
                        item(world, &content, &text("authority")).await?,
                        seq.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            spans = part_8;
            put_item(world, &content, &text("lineage_sha256"), part_9).await?;
            put_item(
                world,
                &content,
                &text("incompleteness"),
                list(vec![text("prior_authority_work_unknown")]),
            )
            .await?;
        }
        let previous = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT * FROM ");
shown_10 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_work:SOURCE_TABLE").await?, ' ', "").await?;
shown_10.push_str(" WHERE room_id=? AND producer_gateway_id=? AND producer_epoch=?");
Val::from(shown_10) }, call(world, "persistence.sqlite.gateway._hosted_work:scope", Args::new([content.clone()])).await?])).await?, "fetchone", Args::default()).await?;
        let previous_record = if !previous.is_none() {
            call(
                world,
                "persistence.sqlite.gateway._hosted_work:validate_stored_locked",
                Args::new([
                    conn.clone(),
                    world
                        .look_up("persistence.sqlite.gateway._hosted_work:SOURCE_TABLE")
                        .await?,
                    previous.clone(),
                ]),
            )
            .await?
        } else {
            Val::None
        };
        let revision = if world.is_true(&previous_record).await? {
            op(
                world,
                Op::Add,
                &item(world, &previous_record, &text("revision")).await?,
                &Val::Int(1),
            )
            .await?
        } else {
            Val::Int(1)
        };
        let mut record = {
            let new_11 = NewDict::default();
            new_11.all(&content, world).await?;
            new_11.put(text("revision"), revision.clone());
            new_11.put(
                text("digest"),
                call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:digest",
                    Args::new([content.clone()]),
                )
                .await?,
            );
            new_11.done()
        };
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite.gateway._hosted_work:encode",
                            Args::new([record.clone()]),
                        )
                        .await?,
                        "encode",
                        Args::new([text("utf-8")]),
                    )
                    .await?]),
            )
            .await?,
            &world
                .look_up("persistence.sqlite.gateway._hosted_work:MAX_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &content,
                    "update",
                    Args::default()
                        .with("tasks", list(vec![]))
                        .with("receipts", list(vec![]))
                        .with("availability", text("unavailable"))
                        .with("reason", text("bounds_exceeded")),
                )
                .await?;
            record = {
                let new_12 = NewDict::default();
                new_12.all(&content, world).await?;
                new_12.put(text("revision"), revision.clone());
                new_12.put(
                    text("digest"),
                    call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:digest",
                        Args::new([content.clone()]),
                    )
                    .await?,
                );
                new_12.done()
            };
        }
        let mut done_13 = block(async {
            call(
                world,
                "persistence.sqlite.gateway._hosted_work:validate",
                Args::new([record.clone()]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.gateway._hosted_work:_validate_roster",
                Args::new([
                    record.clone(),
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &room, &text("members_json")).await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
            if !spans.is_none() {
                call(
                    world,
                    "persistence.sqlite.gateway._hosted_work:validate_provenance",
                    Args::new([record.clone(), spans.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_13 {
            let error_14 = error_14.clone();
            if takes(
                world,
                &error_14,
                &world
                    .look_up("persistence.sqlite.gateway._hosted_work:WorkRecordError")
                    .await?,
            )
            .await?
            {
                done_13 = block(async {
                    if !reason.is_none() {
                        return Err(error_14.clone());
                    }
                    world
                        .call(
                            &content,
                            "update",
                            Args::default()
                                .with("tasks", list(vec![]))
                                .with("receipts", list(vec![]))
                                .with("availability", text("unavailable"))
                                .with("reason", text("unsupported_task")),
                        )
                        .await?;
                    record = call(
                        world,
                        "persistence.sqlite.gateway._hosted_work:validate",
                        Args::new([{
                            let new_15 = NewDict::default();
                            new_15.all(&content, world).await?;
                            new_15.put(text("revision"), revision.clone());
                            new_15.put(
                                text("digest"),
                                call(
                                    world,
                                    "persistence.sqlite.gateway._hosted_work:digest",
                                    Args::new([content.clone()]),
                                )
                                .await?,
                            );
                            new_15.done()
                        }]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_13?;
        if !previous_record.is_none()
            && (equal(
                world,
                &item(world, &previous_record, &text("digest")).await?,
                &item(world, &record, &text("digest")).await?,
            )
            .await?)
        {
            return Ok(previous_record.clone());
        }
        call(
            world,
            "persistence.sqlite.gateway._hosted_work:save_locked",
            Args::new([
                conn.clone(),
                world
                    .look_up("persistence.sqlite.gateway._hosted_work:SOURCE_TABLE")
                    .await?,
                record.clone(),
            ]),
        )
        .await?;
        Ok(record.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway._hosted_work:row_size_sql",
        row_size_sql
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:usage_sql",
        usage_sql
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:initialize",
        initialize
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:_initialize_locked",
        initialize_locked
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:scope_disposition",
        scope_disposition
    ),
    code!("persistence.sqlite.gateway._hosted_work:_guards", guards),
    code!(
        "persistence.sqlite.gateway._hosted_work:validate_stored_locked",
        validate_stored_locked
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:save_locked",
        save_locked
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:_invalid_guards",
        invalid_guards
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:read_history_locked",
        read_history_locked
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:source_prefix_locked",
        source_prefix_locked
    ),
    code!("persistence.sqlite.gateway._hosted_work:_budget", budget),
    code!(
        "persistence.sqlite.gateway._hosted_work:history_anchor",
        history_anchor
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:_capture_tasks",
        capture_tasks
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:capture_transition_locked",
        capture_transition_locked
    ),
    code!(
        "persistence.sqlite.gateway._hosted_work:capture_locked",
        capture_locked
    ),
];
