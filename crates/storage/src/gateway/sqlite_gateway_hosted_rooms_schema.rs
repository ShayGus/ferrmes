//! `persistence.sqlite.gateway._hosted_rooms_schema` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway._hosted_rooms_schema:_parse_ddl_columns`
fn parse_ddl_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ddl = locals.take("ddl");
        let match_ = call(
            world,
            "re:search",
            Args::new([text("EXISTS (\\w+)"), ddl.clone()]),
        )
        .await?;
        if match_.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("hosted rooms DDL missing table name: ");
                        shown_1 += &shown(world, &ddl, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?,
            call(
                world,
                "builtins:frozenset",
                Args::new([call(
                    world,
                    "re:findall",
                    Args::new([
                        text("^\\s*(\\w+) (?:TEXT|INTEGER|REAL)\\b"),
                        item(
                            world,
                            &world
                                .call(&ddl, "split", Args::new([text("("), Val::Int(1)]))
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        world.look_up("re:MULTILINE").await?,
                    ]),
                )
                .await?]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_schema:_remote_run_schema_current`
fn remote_run_schema_current(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let columns = locals.take("columns");
        if !(world.is_true(&world.call(&world.look_up("persistence.sqlite.gateway._hosted_rooms_schema:_REMOTE_RUN_SCHEMA_COLUMNS").await?, "issubset", Args::new([columns.clone()])).await?).await?) {
return Ok(Val::Bool(false));
}
        let pk_rows = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA table_info(hosted_room_remote_runs)")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                if !(world
                    .is_true(&item(world, &row, &Val::Int(5)).await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(row.clone());
            }
            all_1
        });
        Ok(Val::Bool(equal(world, &call(world, "builtins:tuple", Args::new([list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &call(world, "builtins:sorted", Args::new([pk_rows.clone()]).with("key", world.closure("persistence.sqlite.gateway._hosted_rooms_schema:_remote_run_schema_current.<locals>.<lambda>", &[], remote_run_schema_current_lambda, vec![Param { name: "row", kind: "", default: None }], &[]))).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
all_4.push(call(world, "builtins:str", Args::new([item(world, &row, &Val::Int(1)).await?])).await?);
}
all_4 })])).await?, &world.look_up("persistence.sqlite.gateway._hosted_rooms_schema:_REMOTE_RUN_IDENTITY_COLUMNS").await?).await?))
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_schema:_remote_run_schema_current.<locals>.<lambda>`
fn remote_run_schema_current_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(call(
            world,
            "builtins:int",
            Args::new([item(world, &row, &Val::Int(5)).await?]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_schema:_migrate_remote_run_schema`
fn migrate_remote_run_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let columns = call(
            world,
            "persistence.sqlite.gateway._hosted_rooms_schema:table_columns",
            Args::new([conn.clone(), text("hosted_room_remote_runs")]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_rooms_schema:_remote_run_schema_current",
                    Args::new([conn.clone(), columns.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "DROP TABLE IF EXISTS hosted_room_remote_runs_migrating",
                )]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("CREATE TABLE hosted_room_remote_runs_migrating (");
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up(
                                "persistence.sqlite.gateway._hosted_rooms_schema:_REMOTE_RUNS_BODY",
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        if world.is_true(&columns).await? {
            let fallbacks = Val::tuple([
                Val::tuple([text("home_install_id"), text("'legacy'")]),
                Val::tuple([text("authority_gateway_id"), text("'legacy'")]),
                Val::tuple([text("authority_epoch"), text("1")]),
            ]);
            let [part_7, part_8, part_9] = unpack(
                world,
                &world
                    .iterator(&list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &fallbacks).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let [part_5, part_6] = unpack(world, &thing_4).await?;
                            let column = part_5;
                            let default = part_6;
                            all_2.push(if contains(world, &columns, &column).await? {
                                column.clone()
                            } else {
                                default.clone()
                            });
                        }
                        all_2
                    }))
                    .await?,
            )
            .await?;
            let home = part_7;
            let gateway = part_8;
            let epoch = part_9;
            world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("INSERT OR IGNORE INTO hosted_room_remote_runs_migrating(\n                    room_id, home_install_id, authority_gateway_id,\n                    authority_epoch, member_id, task_id,\n                    execution_generation, target_install_id, target_profile,\n                    run_id, session_id, created_at, updated_at\n                )\n                SELECT room_id, ");
shown_10 += &shown(world, &home, ' ', "").await?;
shown_10.push_str(", ");
shown_10 += &shown(world, &gateway, ' ', "").await?;
shown_10.push_str(", ");
shown_10 += &shown(world, &epoch, ' ', "").await?;
shown_10.push_str(", member_id, task_id,\n                       execution_generation, target_install_id, target_profile,\n                       run_id, session_id, created_at, updated_at\n                  FROM hosted_room_remote_runs");
Val::from(shown_10) }])).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([text("DROP TABLE hosted_room_remote_runs")]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([text("ALTER TABLE hosted_room_remote_runs_migrating RENAME TO hosted_room_remote_runs")])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_schema:_migrate_legacy_columns`
fn migrate_legacy_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let columns = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.gateway._hosted_rooms_schema:_LEGACY_COLUMNS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let table = part_3;
            let column = part_4;
            let declaration = part_5;
            let default = part_6;
            if !contains(world, &columns, &table).await? {
                put_item(
                    world,
                    &columns,
                    &table,
                    call(
                        world,
                        "persistence.sqlite.gateway._hosted_rooms_schema:table_columns",
                        Args::new([conn.clone(), table.clone()]),
                    )
                    .await?,
                )
                .await?;
            }
            if !contains(world, &item(world, &columns, &table).await?, &column).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([op(
                            world,
                            Op::Add,
                            &{
                                let mut shown_7 = String::new();
                                shown_7.push_str("ALTER TABLE ");
                                shown_7 += &shown(world, &table, ' ', "").await?;
                                shown_7.push_str(" ADD COLUMN ");
                                shown_7 += &shown(world, &column, ' ', "").await?;
                                shown_7.push_str(" ");
                                shown_7 += &shown(world, &declaration, ' ', "").await?;
                                Val::from(shown_7)
                            },
                            &if !default.is_none() {
                                {
                                    let mut shown_8 = String::new();
                                    shown_8.push_str(" DEFAULT ");
                                    shown_8 += &shown(world, &default, ' ', "").await?;
                                    Val::from(shown_8)
                                }
                            } else {
                                text("")
                            },
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        if !contains(
            world,
            &item(world, &columns, &text("hosted_rooms")).await?,
            &text("event_bytes"),
        )
        .await?
        {
            world.call(&conn, "execute", Args::new([world.call(&world.look_up("persistence.sqlite.gateway._hosted_rooms_schema:_EVENT_BYTES_BACKFILL").await?, "format", Args::default().with("where", text("1"))).await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_schema:_initialize_schema`
fn initialize_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.gateway._hosted_rooms_schema:_SCHEMA_DDL")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let statement = thing_2;
            world
                .call(&conn, "execute", Args::new([statement.clone()]))
                .await?;
        }
        call(
            world,
            "persistence.sqlite.gateway._hosted_rooms_schema:_migrate_legacy_columns",
            Args::new([conn.clone()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([world.call(&world.look_up("persistence.sqlite.gateway._hosted_rooms_schema:_RETIRE_FROM_ROOMS").await?, "format", Args::default().with("where", text("disbanded_at IS NOT NULL"))).await?])).await?;
        call(
            world,
            "persistence.sqlite.gateway._hosted_rooms_schema:_migrate_remote_run_schema",
            Args::new([conn.clone()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_hosted_room_events_cursor ON hosted_room_events(room_id, seq)")])).await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("CREATE INDEX IF NOT EXISTS ");
                    shown_3 += &shown(
                        world,
                        &world
                            .look_up("persistence.sqlite.gateway._hosted_rooms_schema:_KIND_INDEX")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(" ON hosted_room_events(room_id, kind, seq)");
                    Val::from(shown_3)
                }]),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_rooms_schema:_schema_is_current",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway._hosted_rooms_schema:HostedRoomError",
                    Args::new([text("hosted room schema migration did not complete")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_schema:_schema_is_current`
fn schema_is_current(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let actual = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("persistence.sqlite.gateway._hosted_rooms_schema:_REQUIRED_COLUMNS")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let table = part_4;
                let _unused = part_5;
                all_1.push(
                    call(
                        world,
                        "persistence.sqlite.gateway._hosted_rooms_schema:table_columns",
                        Args::new([conn.clone(), table.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        Ok({
            let first_7 = Val::Bool({
                let mut found_8 = true;
                let mut each_10 = Each::of(world, &call(world, "builtins:zip", Args::new([world.look_up("persistence.sqlite.gateway._hosted_rooms_schema:_REQUIRED_COLUMNS").await?, actual.clone()]).with("strict", Val::Bool(true))).await?).await?;
                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                    let [part_14, part_15] = unpack(world, &part_12).await?;
                    let table = part_14;
                    let required = part_15;
                    let columns = part_13;
                    if !(world.is_true(&world.call(&required, "issubset", Args::new([columns.clone()])).await?).await? && ((!equal(world, &table, &text("hosted_room_remote_runs")).await?) || world.is_true(&call(world, "persistence.sqlite.gateway._hosted_rooms_schema:_remote_run_schema_current", Args::new([conn.clone(), columns.clone()])).await?).await?)) {
found_8 = false;
break 'search_9;
}
                }
                found_8
            });
            if world.is_true(&first_7).await? {
                {
                    let first_6 = Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_hosted_room_events_cursor'")])).await?, "fetchone", Args::default()).await?.is_none());
                    if world.is_true(&first_6).await? {
                        Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='index' AND name=?"), Val::tuple([world.look_up("persistence.sqlite.gateway._hosted_rooms_schema:_KIND_INDEX").await?])])).await?, "fetchone", Args::default()).await?.is_none())
                    } else {
                        first_6
                    }
                }
            } else {
                first_7
            }
        })
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_schema:_store_ready`
fn store_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_path = locals.take("db_path");
        let settled = world
            .look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:settled")
            .await?;
        Ok({
            let first_1 = call(
                world,
                "persistence.sqlite.gateway._hosted_rooms_schema:_schema_is_current",
                Args::new([conn.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &settled,
                        "__call__",
                        Args::new([conn.clone(), db_path.clone()]),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_schema:_initialize_store`
fn initialize_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_path = locals.take("db_path");
        let import_legacy_rooms = world
            .look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:import_legacy_rooms")
            .await?;
        call(
            world,
            "persistence.sqlite.gateway._hosted_rooms_schema:_initialize_schema",
            Args::new([conn.clone()]),
        )
        .await?;
        world
            .call(
                &import_legacy_rooms,
                "__call__",
                Args::new([conn.clone(), db_path.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway._hosted_rooms_schema:_parse_ddl_columns",
        parse_ddl_columns
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_schema:_remote_run_schema_current",
        remote_run_schema_current
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_schema:_remote_run_schema_current.<locals>.<lambda>",
        remote_run_schema_current_lambda
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_schema:_migrate_remote_run_schema",
        migrate_remote_run_schema
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_schema:_migrate_legacy_columns",
        migrate_legacy_columns
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_schema:_initialize_schema",
        initialize_schema
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_schema:_schema_is_current",
        schema_is_current
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_schema:_store_ready",
        store_ready
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_schema:_initialize_store",
        initialize_store
    ),
];
