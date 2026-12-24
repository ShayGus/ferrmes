//! `persistence.sqlite.gateway.hosted_room_driver` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway.hosted_room_driver:_task_update`
fn task_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let set_clause = locals.take("set_clause");
        let fence = locals.take("fence");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("UPDATE hosted_room_driver_tasks SET ");
            shown_1 += &shown(world, &set_clause, ' ', "").await?;
            shown_1.push_str(" WHERE room_id=? AND task_id=? AND ");
            shown_1 += &shown(world, &fence, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_generation_update`
fn generation_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let set_clause = locals.take("set_clause");
        let status = locals.take("status");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_task_update",
            Args::new([set_clause.clone(), {
                let mut shown_1 = String::new();
                shown_1.push_str("status='");
                shown_1 += &shown(world, &status, ' ', "").await?;
                shown_1.push_str("' AND ");
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("persistence.sqlite.gateway.hosted_room_driver:_GENERATION_FENCE")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_create_task_table`
fn create_task_table(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("CREATE TABLE IF NOT EXISTS ");
shown_1 += &shown(world, &table, ' ', "").await?;
shown_1.push_str(" (\n            room_id TEXT NOT NULL, task_id TEXT NOT NULL, thread_id TEXT NOT NULL, turn_id TEXT NOT NULL,\n            source_event_seq INTEGER NOT NULL CHECK (source_event_seq >= 1),\n            payload_json TEXT NOT NULL, payload_digest TEXT NOT NULL,\n            status TEXT NOT NULL CHECK (status IN (\n                'queued', 'running', 'settled', 'failed', 'cancelled', 'indeterminate', 'deferred', 'stopping')),\n            execution_generation INTEGER NOT NULL DEFAULT 0 CHECK (execution_generation >= 0),\n            cancel_generation INTEGER NOT NULL DEFAULT 0 CHECK (cancel_generation >= 0),\n            run_gateway_id TEXT, run_process_generation TEXT, run_lease_generation INTEGER, cancel_id TEXT,\n            settlement_id TEXT, settlement_status TEXT, result_json TEXT, created_at REAL NOT NULL,\n            updated_at REAL NOT NULL, started_at REAL, terminal_at REAL, indeterminate_at REAL,\n            PRIMARY KEY (room_id, task_id), UNIQUE (room_id, thread_id, turn_id),\n            FOREIGN KEY (room_id) REFERENCES hosted_rooms(room_id))");
Val::from(shown_1) }])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_initialize_schema`
fn initialize_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS hosted_room_driver_leases (\n            room_id TEXT PRIMARY KEY, gateway_id TEXT NOT NULL,\n            authority_epoch INTEGER NOT NULL CHECK (authority_epoch >= 1), process_generation TEXT NOT NULL,\n            lease_generation INTEGER NOT NULL CHECK (lease_generation >= 1),\n            expires_at REAL NOT NULL, acquired_at REAL NOT NULL, updated_at REAL NOT NULL, released_at REAL,\n            FOREIGN KEY (room_id) REFERENCES hosted_rooms(room_id))")])).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_create_task_table",
            Args::new([conn.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_validate_schema",
            Args::new([conn.clone()]),
        )
        .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([world
                    .call(
                        &world
                            .look_up(
                                "persistence.sqlite.gateway.hosted_room_driver:_TASK_INDEX_SQL",
                            )
                            .await?,
                        "format",
                        Args::default().with("if_not_exists", text("IF NOT EXISTS ")),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_validate_schema`
fn validate_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let columns = Val::tuple([
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:table_columns",
                Args::new([conn.clone(), text("hosted_room_driver_leases")]),
            )
            .await?,
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:table_columns",
                Args::new([conn.clone(), text("hosted_room_driver_tasks")]),
            )
            .await?,
        ]);
        if !equal(
            world,
            &columns,
            &Val::tuple([
                world
                    .look_up("persistence.sqlite.gateway.hosted_room_driver:_LEASE_COLUMNS")
                    .await?,
                world
                    .look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_COLUMNS")
                    .await?,
            ]),
        )
        .await?
        {
            return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_driver:DriverStateError", Args::new([text("unsupported unpublished hosted-room driver schema; recreate the driver tables before starting the driver")])).await?).await);
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("hosted_room_driver_leases"),
                text("hosted_room_driver_tasks"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let table = thing_2;
            if !({
                let mut found_4 = false;
                let mut each_6 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([{
                                        let mut shown_8 = String::new();
                                        shown_8.push_str("PRAGMA foreign_key_list(");
                                        shown_8 += &shown(world, &table, ' ', "").await?;
                                        shown_8.push_str(")");
                                        Val::from(shown_8)
                                    }]),
                                )
                                .await?,
                            "fetchall",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                'search_5: while let Some(thing_7) = each_6.next(world).await? {
                    let row = thing_7;
                    if (equal(
                        world,
                        &item(world, &row, &Val::Int(2)).await?,
                        &text("hosted_rooms"),
                    )
                    .await?)
                        && (equal(
                            world,
                            &item(world, &row, &Val::Int(3)).await?,
                            &text("room_id"),
                        )
                        .await?)
                        && (equal(
                            world,
                            &item(world, &row, &Val::Int(4)).await?,
                            &text("room_id"),
                        )
                        .await?)
                    {
                        found_4 = true;
                        break 'search_5;
                    }
                }
                found_4
            }) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_driver:DriverStateError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3 += &shown(world, &table, ' ', "").await?;
                            shown_3.push_str(" is missing its hosted_rooms foreign key");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_schema_objects_exist`
fn schema_objects_exist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type='table'\n           AND name IN ('hosted_room_driver_leases', 'hosted_room_driver_tasks')")])).await?, "fetchall", Args::default()).await?;
        if !equal(
            world,
            &set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(item(world, &row, &Val::Int(0)).await?);
                }
                all_1
            })
            .await?,
            &set(
                world,
                vec![
                    text("hosted_room_driver_leases"),
                    text("hosted_room_driver_tasks"),
                ],
            )
            .await?,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let index = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_hosted_room_driver_tasks_status'")])).await?, "fetchone", Args::default()).await?;
        Ok(Val::Bool(!index.is_none()))
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_migrate_task_status_constraint`
fn migrate_task_status_constraint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "DROP INDEX IF EXISTS idx_hosted_room_driver_tasks_status",
                )]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_create_task_table",
            Args::new([conn.clone(), text("hosted_room_driver_tasks_next")]),
        )
        .await?;
        let columns = world
            .call(
                &text(", "),
                "join",
                Args::new([world
                    .look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_COLUMN_ORDER")
                    .await?]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("INSERT INTO hosted_room_driver_tasks_next (");
                    shown_1 += &shown(world, &columns, ' ', "").await?;
                    shown_1.push_str(") SELECT ");
                    shown_1 += &shown(world, &columns, ' ', "").await?;
                    shown_1.push_str(" FROM hosted_room_driver_tasks");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text("DROP TABLE hosted_room_driver_tasks")]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([text(
                    "ALTER TABLE hosted_room_driver_tasks_next RENAME TO hosted_room_driver_tasks",
                )]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([world
                    .call(
                        &world
                            .look_up(
                                "persistence.sqlite.gateway.hosted_room_driver:_TASK_INDEX_SQL",
                            )
                            .await?,
                        "format",
                        Args::default().with("if_not_exists", text("")),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_schema_ready`
fn schema_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_schema_objects_exist",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT sql FROM sqlite_master WHERE type='table' AND name='hosted_room_driver_tasks'")])).await?, "fetchone", Args::default()).await?;
        let sql = if world.is_true(&row).await? {
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = item(world, &row, &Val::Int(0)).await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        if !((contains(world, &sql, &text("'stopping'")).await?)
            && (contains(world, &sql, &text("'deferred'")).await?))
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_validate_schema",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_initialize_store`
fn initialize_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_schema_objects_exist",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_migrate_task_status_constraint",
                Args::new([conn.clone()]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_validate_schema",
                Args::new([conn.clone()]),
            )
            .await?;
        } else {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_initialize_schema",
                Args::new([conn.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_lease_from_row`
fn lease_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let reclaimed = locals.take("reclaimed");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:DriverLease",
            Args::default()
                .with("room_id", item(world, &row, &text("room_id")).await?)
                .with("gateway_id", item(world, &row, &text("gateway_id")).await?)
                .with(
                    "authority_epoch",
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("authority_epoch")).await?]),
                    )
                    .await?,
                )
                .with(
                    "process_generation",
                    item(world, &row, &text("process_generation")).await?,
                )
                .with(
                    "lease_generation",
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("lease_generation")).await?]),
                    )
                    .await?,
                )
                .with(
                    "expires_at",
                    call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &row, &text("expires_at")).await?]),
                    )
                    .await?,
                )
                .with("reclaimed", reclaimed.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_task_identity_from_row`
fn task_identity_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:HostedTaskIdentity",
            Args::default()
                .with("room_id", item(world, &row, &text("room_id")).await?)
                .with("task_id", item(world, &row, &text("task_id")).await?)
                .with("thread_id", item(world, &row, &text("thread_id")).await?)
                .with("turn_id", item(world, &row, &text("turn_id")).await?),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_optional`
fn optional(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cast = locals.shared("cast");
        Ok(world.closure(
            "persistence.sqlite.gateway.hosted_room_driver:_optional.<locals>.<lambda>",
            &[],
            optional_lambda,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[("cast", &cast)],
        ))
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_optional.<locals>.<lambda>`
fn optional_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let cast = locals.shared("cast");
        Ok(if !value.is_none() {
            world
                .call(&cast.get(), "__call__", Args::new([value.clone()]))
                .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_task_from_row`
fn task_from_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let idempotent = locals.take("idempotent");
        let mut payload = Val::None;
        let mut encoded_payload = Val::None;
        let mut payload_digest = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:normalize_task_payload",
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
            payload = part_2;
            encoded_payload = part_3;
            payload_digest = part_4;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.look_up("json:JSONDecodeError").await?,
                    world
                        .look_up(
                            "persistence.sqlite.gateway.hosted_room_driver:DriverValidationError",
                        )
                        .await?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_driver:TaskConflictError",
                            Args::new([text("stored task payload is invalid")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        if !equal(
            world,
            &Val::tuple([
                encoded_payload.clone(),
                payload_digest.clone(),
                item(world, &payload, &text("source_event_seq")).await?,
            ]),
            &Val::tuple([
                item(world, &row, &text("payload_json")).await?,
                item(world, &row, &text("payload_digest")).await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("source_event_seq")).await?]),
                )
                .await?,
            ]),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:TaskConflictError",
                    Args::new([text("stored task payload failed its integrity check")]),
                )
                .await?,
            )
            .await);
        }
        let task = {
            let new_6 = NewDict::default();
            new_6.put(
                text("identity"),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_task_identity_from_row",
                    Args::new([row.clone()]),
                )
                .await?,
            );
            new_6.put(text("payload"), payload.clone());
            new_6.done()
        };
        let mut each_7 = Each::of(world, &item(world, &world.look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_COLUMN_ORDER").await?, &slice(world, world.call(&world.look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_COLUMN_ORDER").await?, "index", Args::new([text("payload_digest")])).await?, Val::None, Val::None).await?).await?).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let column = thing_8;
            let new_9 = world.call(&world.call(&world.look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_VIEW_CASTS").await?, "get", Args::new([column.clone(), world.closure("persistence.sqlite.gateway.hosted_room_driver:_task_from_row.<locals>.<lambda>", &[], task_from_row_lambda, vec![Param { name: "v", kind: "", default: None }], &[])])).await?, "__call__", Args::new([item(world, &row, &column).await?])).await?;
            put_item(
                world,
                &task,
                &if equal(world, &column, &text("result_json")).await? {
                    text("result")
                } else {
                    column.clone()
                },
                new_9,
            )
            .await?;
        }
        put_item(world, &task, &text("idempotent"), idempotent.clone()).await?;
        Ok(task.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_task_from_row.<locals>.<lambda>`
fn task_from_row_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let v = locals.take("v");
        Ok(v.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_load_task`
fn load_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let identity = locals.take("identity");
        let required = locals.take("required");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            world
                                .look_up(
                                    "persistence.sqlite.gateway.hosted_room_driver:_SELECT_TASK",
                                )
                                .await?,
                            Val::tuple([
                                world.get(&identity, "room_id").await?,
                                world.get(&identity, "task_id").await?,
                            ]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            if world.is_true(&required).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_driver:TaskConflictError",
                        Args::new([text("task does not exist")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::None);
        }
        if !equal(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_task_identity_from_row",
                Args::new([row.clone()]),
            )
            .await?,
            &identity,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:TaskConflictError",
                    Args::new([text("task_id is already bound to a different turn")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_tasks_in_order`
fn tasks_in_order(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let status = locals.take("status");
        let [part_1, part_2] = unpack(
            world,
            &if status.is_none() {
                Val::tuple([text(""), Val::tuple([room_id.clone()])])
            } else {
                Val::tuple([
                    text(" AND status=?"),
                    Val::tuple([room_id.clone(), status.clone()]),
                ])
            },
        )
        .await?;
        let where_ = part_1;
        let params = part_2;
        let sql = {
            let mut shown_3 = String::new();
            shown_3.push_str("SELECT * FROM hosted_room_driver_tasks WHERE room_id=?");
            shown_3 += &shown(world, &where_, ' ', "").await?;
            shown_3.push_str(" ");
            shown_3 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_ORDER")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        };
        world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_load_active_room`
fn load_active_room(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let mut row = Val::None;
        let mut done_1 = block(async {
row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT room_id, authority_gateway_id, authority_epoch, disbanded_at FROM hosted_rooms WHERE room_id=?"), Val::tuple([room_id.clone()])])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
if contains(world, &world.call(&call(world, "builtins:str", Args::new([exc.clone()])).await?, "lower", Args::default()).await?, &text("no such table")).await? {
return Err(raised_from(world, &call(world, "persistence.sqlite.gateway.hosted_room_driver:RoomUnavailableError", Args::new([text("hosted room does not exist")])).await?, &exc).await);
}
return Err(error_2.clone());
}).await;
            }
        }
        done_1?;
        if row.is_none() || (!item(world, &row, &text("disbanded_at")).await?.is_none()) {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:RoomUnavailableError",
                    Args::new([if row.is_none() {
                        text("hosted room does not exist")
                    } else {
                        text("hosted room is disbanded")
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_require_room_authority`
fn require_room_authority(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let gateway_id = locals.take("gateway_id");
        let epoch = locals.take("epoch");
        let room = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_load_active_room",
            Args::new([conn.clone(), room_id.clone()]),
        )
        .await?;
        if (!equal(
            world,
            &item(world, &room, &text("authority_gateway_id")).await?,
            &gateway_id,
        )
        .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &room, &text("authority_epoch")).await?]),
                )
                .await?,
                &epoch,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:StaleLeaseError",
                    Args::new([text("hosted room authority changed")]),
                )
                .await?,
            )
            .await);
        }
        Ok(room.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_run_fence`
fn run_fence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease = locals.take("lease");
        Ok(Val::tuple([
            world.get(&lease, "gateway_id").await?,
            world.get(&lease, "process_generation").await?,
            world.get(&lease, "lease_generation").await?,
        ]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_lease_row_matches`
fn lease_row_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let lease = locals.take("lease");
        Ok(Val::Bool(
            !row.is_none()
                && (equal(
                    world,
                    &Val::tuple([
                        item(world, &row, &text("gateway_id")).await?,
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("authority_epoch")).await?]),
                        )
                        .await?,
                        item(world, &row, &text("process_generation")).await?,
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("lease_generation")).await?]),
                        )
                        .await?,
                    ]),
                    &Val::tuple([
                        world.get(&lease, "gateway_id").await?,
                        world.get(&lease, "authority_epoch").await?,
                        world.get(&lease, "process_generation").await?,
                        world.get(&lease, "lease_generation").await?,
                    ]),
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_require_active_lease`
fn require_active_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let lease = locals.take("lease");
        let now = locals.take("now");
        let allow_expired = locals.take("allow_expired");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_room_authority",
            Args::new([
                conn.clone(),
                world.get(&lease, "room_id").await?,
                world.get(&lease, "gateway_id").await?,
                world.get(&lease, "authority_epoch").await?,
            ]),
        )
        .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            world
                                .look_up(
                                    "persistence.sqlite.gateway.hosted_room_driver:_SELECT_LEASE",
                                )
                                .await?,
                            Val::tuple([world.get(&lease, "room_id").await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_lease_row_matches",
                    Args::new([row.clone(), lease.clone()]),
                )
                .await?,
            )
            .await?)
            || (!item(world, &row, &text("released_at")).await?.is_none())
            || (!world.is_true(&allow_expired).await?
                && (ordered(
                    world,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &row, &text("expires_at")).await?]),
                    )
                    .await?,
                    &now,
                    std::cmp::Ordering::is_le,
                )
                .await?))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:StaleLeaseError",
                    Args::new([text("driver lease is stale or expired")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_settlement`
fn settlement(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let settlement_id = locals.shared("settlement_id");
        let status = locals.shared("status");
        let result = locals.take("result");
        let now = locals.take("now");
        let result_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:compact_json",
                Args::new([result.clone()]),
            )
            .await?,
        );
        let replay = world.closure(
            "persistence.sqlite.gateway.hosted_room_driver:_settlement.<locals>.replay",
            &[],
            settlement_replay,
            vec![Param {
                name: "row",
                kind: "",
                default: None,
            }],
            &[
                ("result_json", &result_json),
                ("settlement_id", &settlement_id),
                ("status", &status),
            ],
        );
        Ok(Val::tuple([
            replay.clone(),
            Val::tuple([
                status.get(),
                settlement_id.get(),
                status.get(),
                result_json.get(),
                now.clone(),
                now.clone(),
            ]),
        ]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_settlement.<locals>.replay`
fn settlement_replay(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let result_json = locals.shared("result_json");
        let settlement_id = locals.shared("settlement_id");
        let status = locals.shared("status");
        if item(world, &row, &text("settlement_id")).await?.is_none() {
            return Ok(Val::None);
        }
        if equal(
            world,
            &Val::tuple([
                item(world, &row, &text("settlement_id")).await?,
                item(world, &row, &text("settlement_status")).await?,
                item(world, &row, &text("result_json")).await?,
            ]),
            &Val::tuple([settlement_id.get(), status.get(), result_json.get()]),
        )
        .await?
        {
            return call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
                Args::new([row.clone()]).with("idempotent", Val::Bool(true)),
            )
            .await;
        }
        return Err(raised(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:TaskConflictError",
                Args::new([text("task already has a different terminal settlement")]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_cancel_replay`
fn cancel_replay(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cancel_id = locals.shared("cancel_id");
        let status = locals.shared("status");
        Ok(world.closure(
            "persistence.sqlite.gateway.hosted_room_driver:_cancel_replay.<locals>.<lambda>",
            &[],
            cancel_replay_lambda,
            vec![Param {
                name: "row",
                kind: "",
                default: None,
            }],
            &[("cancel_id", &cancel_id), ("status", &status)],
        ))
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_cancel_replay.<locals>.<lambda>`
fn cancel_replay_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let cancel_id = locals.shared("cancel_id");
        let status = locals.shared("status");
        Ok(
            if (equal(
                world,
                &item(world, &row, &text("status")).await?,
                &status.get(),
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &row, &text("cancel_id")).await?,
                    &cancel_id.get(),
                )
                .await?)
            {
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
                    Args::new([row.clone()]).with("idempotent", Val::Bool(true)),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_generations_match`
fn generations_match(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let status = locals.take("status");
        let execution_generation = locals.take("execution_generation");
        let cancel_generation = locals.take("cancel_generation");
        Ok(Val::Bool(
            equal(
                world,
                &Val::tuple([
                    item(world, &row, &text("status")).await?,
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("execution_generation")).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("cancel_generation")).await?]),
                    )
                    .await?,
                ]),
                &Val::tuple([
                    status.clone(),
                    execution_generation.clone(),
                    cancel_generation.clone(),
                ]),
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:_require_cancel_generation`
fn require_cancel_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let expected_cancel_generation = locals.take("expected_cancel_generation");
        if !equal(
            world,
            &call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("cancel_generation")).await?]),
            )
            .await?,
            &expected_cancel_generation,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:StaleTaskError",
                    Args::new([text("task cancellation generation changed")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.__init__`
fn sqlite_hosted_room_driver_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world
            .set(
                &this,
                "_files",
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:HostedFiles",
                    Args::new([
                        store.clone(),
                        Val::tuple([world
                            .look_up("persistence.sqlite.gateway.hosted_room_driver:DRIVER_STEP")
                            .await?]),
                    ]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_room_files",
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:HostedFiles",
                    Args::new([
                        store.clone(),
                        Val::tuple([world
                            .look_up("persistence.sqlite.gateway.hosted_room_driver:ROOMS_STEP")
                            .await?]),
                    ]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_bare_files",
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:HostedFiles",
                    Args::new([store.clone()]),
                )
                .await?,
            )
            .await?;
        world
            .set(&this, "_read_only", world.get(&store, "read_only").await?)
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._transition`
fn sqlite_hosted_room_driver_repository_transition(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let identity = locals.shared("identity");
        let sql = locals.shared("sql");
        let set_params = locals.take("set_params");
        let fence_params = locals.take("fence_params");
        let stale = locals.shared("stale");
        let now = locals.shared("now");
        let lease = locals.shared("lease");
        let lease_first = locals.shared("lease_first");
        let replay = locals.shared("replay");
        let guard = locals.shared("guard");
        let allow_expired_lease = locals.shared("allow_expired_lease");
        let params = Shared::of(Val::tuple({
            let mut all_1 = Vec::new();
            all_1.extend(world.items(&set_params).await?);
            all_1.push(world.get(&identity.get(), "room_id").await?);
            all_1.push(world.get(&identity.get(), "task_id").await?);
            all_1.extend(world.items(&fence_params).await?);
            all_1
        }));
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._transition.<locals>._txn", &[], sqlite_hosted_room_driver_repository_transition_txn, vec![Param { name: "conn", kind: "", default: None }], &[("allow_expired_lease", &allow_expired_lease), ("guard", &guard), ("identity", &identity), ("lease", &lease), ("lease_first", &lease_first), ("now", &now), ("params", &params), ("replay", &replay), ("sql", &sql), ("stale", &stale)]);
        let scope_2 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._transition.<locals>._txn`
fn sqlite_hosted_room_driver_repository_transition_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let allow_expired_lease = locals.shared("allow_expired_lease");
        let guard = locals.shared("guard");
        let identity = locals.shared("identity");
        let lease = locals.shared("lease");
        let lease_first = locals.shared("lease_first");
        let now = locals.shared("now");
        let params = locals.shared("params");
        let replay = locals.shared("replay");
        let sql = locals.shared("sql");
        let stale = locals.shared("stale");
        if !lease.get().is_none() && world.is_true(&lease_first.get()).await? {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_require_active_lease",
                Args::new([conn.clone(), lease.get()]).with("now", now.get()),
            )
            .await?;
        }
        let row = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_load_task",
            Args::new([conn.clone(), identity.get()]),
        )
        .await?;
        let mut replayed = Val::None;
        if !replay.get().is_none()
            && (!{
                replayed = world
                    .call(&replay.get(), "__call__", Args::new([row.clone()]))
                    .await?;
                replayed.clone()
            }
            .is_none())
        {
            return Ok(replayed.clone());
        }
        if !lease.get().is_none() && !world.is_true(&lease_first.get()).await? {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_require_active_lease",
                Args::new([conn.clone(), lease.get()])
                    .with("now", now.get())
                    .with("allow_expired", allow_expired_lease.get()),
            )
            .await?;
        }
        if !guard.get().is_none() {
            world
                .call(&guard.get(), "__call__", Args::new([row.clone()]))
                .await?;
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:fenced_update",
            Args::new([
                conn.clone(),
                sql.get(),
                params.get(),
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:StaleTaskError",
                    Args::new([stale.get()]),
                )
                .await?,
            ]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:capture_transition_locked",
            Args::new([conn.clone(), world.get(&identity.get(), "room_id").await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
            Args::new([call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_load_task",
                Args::new([conn.clone(), identity.get()]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._generation_transition`
fn sqlite_hosted_room_driver_repository_generation_transition(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let name = locals.take("name");
        let execution_generation = locals.shared("execution_generation");
        let cancel_generation = locals.shared("cancel_generation");
        let now = locals.take("now");
        let set_params = locals.take("set_params");
        let replay = locals.take("replay");
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &item(
                world,
                &world
                    .look_up(
                        "persistence.sqlite.gateway.hosted_room_driver:_GENERATION_TRANSITIONS",
                    )
                    .await?,
                &name,
            )
            .await?,
        )
        .await?;
        let status = Shared::of(part_1);
        let set_clause = part_2;
        let generation_stale = Shared::of(part_3);
        let stale = part_4;
        let guard = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._generation_transition.<locals>.guard", &[], sqlite_hosted_room_driver_repository_generation_transition_guard, vec![Param { name: "row", kind: "", default: None }], &[("cancel_generation", &cancel_generation), ("execution_generation", &execution_generation), ("generation_stale", &generation_stale), ("status", &status)]);
        world
            .call(
                &this,
                "_transition",
                Args::new([placement.clone(), identity.clone()])
                    .with("lease", lease.clone())
                    .with("now", now.clone())
                    .with("replay", replay.clone())
                    .with("guard", guard.clone())
                    .with(
                        "sql",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_driver:_generation_update",
                            Args::new([set_clause.clone(), status.get()]),
                        )
                        .await?,
                    )
                    .with("set_params", set_params.clone())
                    .with(
                        "fence_params",
                        Val::tuple([execution_generation.get(), cancel_generation.get()]),
                    )
                    .with("stale", stale.clone()),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._generation_transition.<locals>.guard`
fn sqlite_hosted_room_driver_repository_generation_transition_guard(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let cancel_generation = locals.shared("cancel_generation");
        let execution_generation = locals.shared("execution_generation");
        let generation_stale = locals.shared("generation_stale");
        let status = locals.shared("status");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_generations_match",
                    Args::new([
                        row.clone(),
                        status.get(),
                        execution_generation.get(),
                        cancel_generation.get(),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:StaleTaskError",
                    Args::new([generation_stale.get()]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._run_fence_transition`
fn sqlite_hosted_room_driver_repository_run_fence_transition(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let attempt = locals.shared("attempt");
        let guard_stale = locals.shared("guard_stale");
        let lease_generation = locals.shared("lease_generation");
        let transition = locals.take("transition");
        let lease = Shared::of(world.get(&attempt.get(), "lease").await?);
        let guard = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._run_fence_transition.<locals>.guard", &[], sqlite_hosted_room_driver_repository_run_fence_transition_guard, vec![Param { name: "row", kind: "", default: None }], &[("attempt", &attempt), ("guard_stale", &guard_stale), ("lease", &lease), ("lease_generation", &lease_generation)]);
        world
            .call(
                &this,
                "_transition",
                Args::new([
                    placement.clone(),
                    world.get(&attempt.get(), "identity").await?,
                ])
                .with("lease", lease.get())
                .with("guard", guard.clone())
                .with(
                    "fence_params",
                    Val::tuple({
                        let mut all_1 = Vec::new();
                        all_1.push(world.get(&attempt.get(), "execution_generation").await?);
                        all_1.push(world.get(&attempt.get(), "cancel_generation").await?);
                        all_1.extend(
                            world
                                .items(
                                    &call(
                                        world,
                                        "persistence.sqlite.gateway.hosted_room_driver:_run_fence",
                                        Args::new([lease.get()]),
                                    )
                                    .await?,
                                )
                                .await?,
                        );
                        all_1
                    }),
                )
                .all_named(&transition, world)
                .await?,
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._run_fence_transition.<locals>.guard`
fn sqlite_hosted_room_driver_repository_run_fence_transition_guard(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let attempt = locals.shared("attempt");
        let guard_stale = locals.shared("guard_stale");
        let lease = locals.shared("lease");
        let lease_generation = locals.shared("lease_generation");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_generations_match",
                    Args::new([
                        row.clone(),
                        text("running"),
                        world.get(&attempt.get(), "execution_generation").await?,
                        world.get(&attempt.get(), "cancel_generation").await?,
                    ]),
                )
                .await?,
            )
            .await?)
            || (!equal(
                world,
                &Val::tuple([
                    item(world, &row, &text("run_gateway_id")).await?,
                    item(world, &row, &text("run_process_generation")).await?,
                    world
                        .call(
                            &lease_generation.get(),
                            "__call__",
                            Args::new([item(world, &row, &text("run_lease_generation")).await?]),
                        )
                        .await?,
                ]),
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_run_fence",
                    Args::new([lease.get()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:StaleTaskError",
                    Args::new([guard_stale.get()]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.acquire_lease`
fn sqlite_hosted_room_driver_repository_acquire_lease(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let gateway_id = locals.shared("gateway_id");
        let authority_epoch = locals.shared("authority_epoch");
        let process_generation = locals.shared("process_generation");
        let ttl_seconds = locals.take("ttl_seconds");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let expires_at = Shared::of(
            op(
                world,
                Op::Add,
                &now.get(),
                &call(world, "builtins:float", Args::new([ttl_seconds.clone()])).await?,
            )
            .await?,
        );
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.acquire_lease.<locals>._txn", &[], sqlite_hosted_room_driver_repository_acquire_lease_txn, vec![Param { name: "conn", kind: "", default: None }], &[("authority_epoch", &authority_epoch), ("expires_at", &expires_at), ("gateway_id", &gateway_id), ("now", &now), ("process_generation", &process_generation), ("room_id", &room_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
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

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.acquire_lease.<locals>._txn`
fn sqlite_hosted_room_driver_repository_acquire_lease_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let authority_epoch = locals.shared("authority_epoch");
        let expires_at = locals.shared("expires_at");
        let gateway_id = locals.shared("gateway_id");
        let now = locals.shared("now");
        let process_generation = locals.shared("process_generation");
        let room_id = locals.shared("room_id");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_room_authority",
            Args::new([
                conn.clone(),
                room_id.get(),
                gateway_id.get(),
                authority_epoch.get(),
            ]),
        )
        .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            world
                                .look_up(
                                    "persistence.sqlite.gateway.hosted_room_driver:_SELECT_LEASE",
                                )
                                .await?,
                            Val::tuple([room_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_driver_leases (\n                           room_id, gateway_id, authority_epoch, process_generation, lease_generation,\n                           expires_at, acquired_at, updated_at, released_at\n                       ) VALUES (?, ?, ?, ?, 1, ?, ?, ?, NULL)"), Val::tuple([room_id.get(), gateway_id.get(), authority_epoch.get(), process_generation.get(), expires_at.get(), now.get(), now.get()])])).await?;
            return call(world, "persistence.sqlite.gateway.hosted_room_driver:_lease_from_row", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_driver:_SELECT_LEASE").await?, Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?])).await;
        }
        let same_authority = Val::Bool(
            (equal(
                world,
                &item(world, &row, &text("gateway_id")).await?,
                &gateway_id.get(),
            )
            .await?)
                && (equal(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("authority_epoch")).await?]),
                    )
                    .await?,
                    &authority_epoch.get(),
                )
                .await?),
        );
        let live = Val::Bool(
            (item(world, &row, &text("released_at")).await?.is_none())
                && (ordered(
                    world,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &row, &text("expires_at")).await?]),
                    )
                    .await?,
                    &now.get(),
                    std::cmp::Ordering::is_gt,
                )
                .await?),
        );
        if world.is_true(&same_authority).await?
            && (equal(
                world,
                &item(world, &row, &text("process_generation")).await?,
                &process_generation.get(),
            )
            .await?)
            && world.is_true(&live).await?
        {
            let renewed_expiry = call(
                world,
                "builtins:max",
                Args::new([
                    call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &row, &text("expires_at")).await?]),
                    )
                    .await?,
                    expires_at.get(),
                ]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_driver_leases SET expires_at=?, updated_at=? WHERE room_id=? AND lease_generation=?"), Val::tuple([renewed_expiry.clone(), now.get(), room_id.get(), call(world, "builtins:int", Args::new([item(world, &row, &text("lease_generation")).await?])).await?])])).await?;
            return call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_lease_from_row",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1
                        .all(
                            &call(world, "builtins:dict", Args::new([row.clone()])).await?,
                            world,
                        )
                        .await?;
                    new_1.put(text("expires_at"), renewed_expiry.clone());
                    new_1.done()
                }]),
            )
            .await;
        }
        if world.is_true(&same_authority).await? && world.is_true(&live).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:LeaseHeldError",
                    Args::new([text("room driver lease is held by another generation")]),
                )
                .await?,
            )
            .await);
        }
        call(world, "persistence.sqlite.gateway.hosted_room_driver:fenced_update", Args::new([conn.clone(), text("UPDATE hosted_room_driver_leases\n                   SET gateway_id=?, authority_epoch=?, process_generation=?, lease_generation=lease_generation + 1,\n                       expires_at=?, acquired_at=?, updated_at=?, released_at=NULL\n                   WHERE room_id=? AND lease_generation=? AND (\n                       gateway_id != ? OR authority_epoch != ? OR released_at IS NOT NULL OR expires_at <= ?)"), Val::tuple([gateway_id.get(), authority_epoch.get(), process_generation.get(), expires_at.get(), now.get(), now.get(), room_id.get(), call(world, "builtins:int", Args::new([item(world, &row, &text("lease_generation")).await?])).await?, gateway_id.get(), authority_epoch.get(), now.get()]), call(world, "persistence.sqlite.gateway.hosted_room_driver:LeaseHeldError", Args::new([text("room driver lease changed during acquisition")])).await?])).await?;
        call(world, "persistence.sqlite.gateway.hosted_room_driver:_lease_from_row", Args::new([world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_driver:_SELECT_LEASE").await?, Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?]).with("reclaimed", Val::Bool(true))).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.renew_lease`
fn sqlite_hosted_room_driver_repository_renew_lease(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lease = locals.shared("lease");
        let placement = locals.take("placement");
        let ttl_seconds = locals.take("ttl_seconds");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let requested_expiry = Shared::of(
            op(
                world,
                Op::Add,
                &now.get(),
                &call(world, "builtins:float", Args::new([ttl_seconds.clone()])).await?,
            )
            .await?,
        );
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.renew_lease.<locals>._txn", &[], sqlite_hosted_room_driver_repository_renew_lease_txn, vec![Param { name: "conn", kind: "", default: None }], &[("lease", &lease), ("now", &now), ("requested_expiry", &requested_expiry)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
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

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.renew_lease.<locals>._txn`
fn sqlite_hosted_room_driver_repository_renew_lease_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let lease = locals.shared("lease");
        let now = locals.shared("now");
        let requested_expiry = locals.shared("requested_expiry");
        let current = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_active_lease",
            Args::new([conn.clone(), lease.get()]).with("now", now.get()),
        )
        .await?;
        let expires_at = call(
            world,
            "builtins:max",
            Args::new([
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &current, &text("expires_at")).await?]),
                )
                .await?,
                requested_expiry.get(),
            ]),
        )
        .await?;
        call(world, "persistence.sqlite.gateway.hosted_room_driver:fenced_update", Args::new([conn.clone(), text("UPDATE hosted_room_driver_leases SET expires_at=?, updated_at=?\n                   WHERE room_id=? AND gateway_id=? AND process_generation=?\n                     AND lease_generation=? AND released_at IS NULL AND expires_at > ?"), Val::tuple({ let mut all_1 = Vec::new();
all_1.push(expires_at.clone());
all_1.push(now.get());
all_1.push(world.get(&lease.get(), "room_id").await?);
all_1.extend(world.items(&call(world, "persistence.sqlite.gateway.hosted_room_driver:_run_fence", Args::new([lease.get()])).await?).await?);
all_1.push(now.get());
all_1 }), call(world, "persistence.sqlite.gateway.hosted_room_driver:StaleLeaseError", Args::new([text("driver lease changed during renewal")])).await?])).await?;
        call(
            world,
            "dataclasses:replace",
            Args::new([lease.get()])
                .with("expires_at", expires_at.clone())
                .with("reclaimed", Val::Bool(false)),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.release_lease`
fn sqlite_hosted_room_driver_repository_release_lease(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lease = locals.shared("lease");
        let placement = locals.take("placement");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.release_lease.<locals>._txn", &[], sqlite_hosted_room_driver_repository_release_lease_txn, vec![Param { name: "conn", kind: "", default: None }], &[("lease", &lease), ("now", &now)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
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

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.release_lease.<locals>._txn`
fn sqlite_hosted_room_driver_repository_release_lease_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let lease = locals.shared("lease");
        let now = locals.shared("now");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_room_authority",
            Args::new([
                conn.clone(),
                world.get(&lease.get(), "room_id").await?,
                world.get(&lease.get(), "gateway_id").await?,
                world.get(&lease.get(), "authority_epoch").await?,
            ]),
        )
        .await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            world
                                .look_up(
                                    "persistence.sqlite.gateway.hosted_room_driver:_SELECT_LEASE",
                                )
                                .await?,
                            Val::tuple([world.get(&lease.get(), "room_id").await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_lease_row_matches",
                    Args::new([row.clone(), lease.get()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:StaleLeaseError",
                    Args::new([text("driver lease is stale")]),
                )
                .await?,
            )
            .await);
        }
        if !item(world, &row, &text("released_at")).await?.is_none() {
            return call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:LeaseRelease",
                Args::default()
                    .with(
                        "lease",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_driver:_lease_from_row",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    )
                    .with("idempotent", Val::Bool(true)),
            )
            .await;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:float",
                Args::new([item(world, &row, &text("expires_at")).await?]),
            )
            .await?,
            &now.get(),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:StaleLeaseError",
                    Args::new([text("driver lease expired before release")]),
                )
                .await?,
            )
            .await);
        }
        if !world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM hosted_room_driver_tasks WHERE room_id=? AND status='running' LIMIT 1"), Val::tuple([world.get(&lease.get(), "room_id").await?])])).await?, "fetchone", Args::default()).await?.is_none() {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_driver:InvalidTaskTransitionError", Args::new([text("cannot release a room lease while tasks are running")])).await?).await);
}
        world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_driver_leases SET expires_at=?, updated_at=?, released_at=?\n                   WHERE room_id=? AND lease_generation=?"), Val::tuple([now.get(), now.get(), now.get(), world.get(&lease.get(), "room_id").await?, world.get(&lease.get(), "lease_generation").await?])])).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:LeaseRelease",
            Args::default()
                .with(
                    "lease",
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_driver:_lease_from_row",
                        Args::new([{
                            let new_1 = NewDict::default();
                            new_1
                                .all(
                                    &call(world, "builtins:dict", Args::new([row.clone()])).await?,
                                    world,
                                )
                                .await?;
                            new_1.put(text("expires_at"), now.get());
                            new_1.put(text("updated_at"), now.get());
                            new_1.put(text("released_at"), now.get());
                            new_1.done()
                        }]),
                    )
                    .await?,
                )
                .with("idempotent", Val::Bool(false)),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.admit_task`
fn sqlite_hosted_room_driver_repository_admit_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.shared("identity");
        let placement = locals.take("placement");
        let payload = locals.take("payload");
        let now = locals.shared("now");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:normalize_task_payload",
                Args::new([call(world, "builtins:dict", Args::new([payload.clone()])).await?]),
            )
            .await?,
        )
        .await?;
        let normalized_payload = Shared::of(part_1);
        let payload_json = Shared::of(part_2);
        let payload_digest = Shared::of(part_3);
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.admit_task.<locals>._txn", &[], sqlite_hosted_room_driver_repository_admit_task_txn, vec![Param { name: "conn", kind: "", default: None }], &[("identity", &identity), ("normalized_payload", &normalized_payload), ("now", &now), ("payload_digest", &payload_digest), ("payload_json", &payload_json)]);
        let scope_4 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.admit_task.<locals>._txn`
fn sqlite_hosted_room_driver_repository_admit_task_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let identity = locals.shared("identity");
        let normalized_payload = locals.shared("normalized_payload");
        let now = locals.shared("now");
        let payload_digest = locals.shared("payload_digest");
        let payload_json = locals.shared("payload_json");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_load_active_room",
            Args::new([conn.clone(), world.get(&identity.get(), "room_id").await?]),
        )
        .await?;
        let existing = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_load_task",
            Args::new([conn.clone(), identity.get()]).with("required", Val::Bool(false)),
        )
        .await?;
        if !existing.is_none() {
            if (!equal(
                world,
                &item(world, &existing, &text("payload_digest")).await?,
                &payload_digest.get(),
            )
            .await?)
                || (!equal(
                    world,
                    &item(world, &existing, &text("payload_json")).await?,
                    &payload_json.get(),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_driver:TaskConflictError",
                        Args::new([text("task_id is already bound to a different payload")]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
                Args::new([existing.clone()]).with("idempotent", Val::Bool(true)),
            )
            .await;
        }
        if !world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM hosted_room_driver_tasks WHERE room_id=? AND thread_id=? AND turn_id=?"), Val::tuple([world.get(&identity.get(), "room_id").await?, world.get(&identity.get(), "thread_id").await?, world.get(&identity.get(), "turn_id").await?])])).await?, "fetchone", Args::default()).await?.is_none() {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_driver:TaskConflictError", Args::new([text("thread_id and turn_id are already bound to a task")])).await?).await);
}
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_driver_tasks (\n                       room_id, task_id, thread_id, turn_id, source_event_seq, payload_json, payload_digest,\n                       status, execution_generation, cancel_generation, created_at, updated_at\n                   ) VALUES (?, ?, ?, ?, ?, ?, ?, 'queued', 0, 0, ?, ?)"), Val::tuple({ let mut all_1 = Vec::new();
all_1.extend(world.items(&call(world, "dataclasses:astuple", Args::new([identity.get()])).await?).await?);
all_1.push(item(world, &normalized_payload.get(), &text("source_event_seq")).await?);
all_1.push(payload_json.get());
all_1.push(payload_digest.get());
all_1.push(now.get());
all_1.push(now.get());
all_1 })])).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:capture_transition_locked",
            Args::new([conn.clone(), world.get(&identity.get(), "room_id").await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
            Args::new([call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_load_task",
                Args::new([conn.clone(), identity.get()]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.start_task`
fn sqlite_hosted_room_driver_repository_start_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.shared("identity");
        let lease = locals.shared("lease");
        let placement = locals.take("placement");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.start_task.<locals>._txn", &[], sqlite_hosted_room_driver_repository_start_task_txn, vec![Param { name: "conn", kind: "", default: None }], &[("expected_cancel_generation", &expected_cancel_generation), ("identity", &identity), ("lease", &lease), ("now", &now)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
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

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.start_task.<locals>._txn`
fn sqlite_hosted_room_driver_repository_start_task_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        let identity = locals.shared("identity");
        let lease = locals.shared("lease");
        let now = locals.shared("now");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_active_lease",
            Args::new([conn.clone(), lease.get()]).with("now", now.get()),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_load_task",
            Args::new([conn.clone(), identity.get()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_cancel_generation",
            Args::new([row.clone(), expected_cancel_generation.get()]),
        )
        .await?;
        if !equal(
            world,
            &item(world, &row, &text("status")).await?,
            &text("queued"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:InvalidTaskTransitionError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("cannot start task in state '");
                        shown_1 +=
                            &shown(world, &item(world, &row, &text("status")).await?, ' ', "")
                                .await?;
                        shown_1.push_str("'");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("SELECT task_id, status FROM hosted_room_driver_tasks\n                   WHERE room_id=? AND status IN ('running', 'indeterminate', 'stopping') ");
shown_2 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_ORDER").await?, ' ', "").await?;
shown_2.push_str(" LIMIT 1");
Val::from(shown_2) }, Val::tuple([world.get(&identity.get(), "room_id").await?])])).await?, "fetchone", Args::default()).await?.is_none() {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_driver:InvalidTaskTransitionError", Args::new([text("room recovery must resolve the prior task before starting new work")])).await?).await);
}
        let next_queued = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT task_id FROM hosted_room_driver_tasks WHERE room_id=? AND status='queued' ");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_ORDER").await?, ' ', "").await?;
shown_3.push_str(" LIMIT 1");
Val::from(shown_3) }, Val::tuple([world.get(&identity.get(), "room_id").await?])])).await?, "fetchone", Args::default()).await?;
        if next_queued.is_none()
            || (!equal(
                world,
                &item(world, &next_queued, &text("task_id")).await?,
                &world.get(&identity.get(), "task_id").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:InvalidTaskTransitionError",
                    Args::new([text("task is not next in the hosted room event order")]),
                )
                .await?,
            )
            .await);
        }
        let execution_generation = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("execution_generation")).await?]),
            )
            .await?,
            &Val::Int(1),
        )
        .await?;
        call(world, "persistence.sqlite.gateway.hosted_room_driver:fenced_update", Args::new([conn.clone(), text("UPDATE hosted_room_driver_tasks\n                   SET status='running', execution_generation=?, run_gateway_id=?, run_process_generation=?,\n                       run_lease_generation=?, started_at=?, updated_at=?\n                   WHERE room_id=? AND task_id=? AND status='queued' AND cancel_generation=?"), Val::tuple({ let mut all_4 = Vec::new();
all_4.push(execution_generation.clone());
all_4.extend(world.items(&call(world, "persistence.sqlite.gateway.hosted_room_driver:_run_fence", Args::new([lease.get()])).await?).await?);
all_4.push(now.get());
all_4.push(now.get());
all_4.push(world.get(&identity.get(), "room_id").await?);
all_4.push(world.get(&identity.get(), "task_id").await?);
all_4.push(expected_cancel_generation.get());
all_4 }), call(world, "persistence.sqlite.gateway.hosted_room_driver:StaleTaskError", Args::new([text("task changed during start")])).await?])).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:capture_transition_locked",
            Args::new([conn.clone(), world.get(&identity.get(), "room_id").await?]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:TaskAttempt",
            Args::default()
                .with("identity", identity.get())
                .with("lease", lease.get())
                .with("execution_generation", execution_generation.clone())
                .with("cancel_generation", expected_cancel_generation.get()),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.settle_task`
fn sqlite_hosted_room_driver_repository_settle_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attempt = locals.take("attempt");
        let placement = locals.take("placement");
        let settlement_id = locals.take("settlement_id");
        let status = locals.take("status");
        let result = locals.take("result");
        let mut now = locals.take("now");
        let allow_expired_lease = locals.take("allow_expired_lease");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_settlement",
                Args::new([
                    settlement_id.clone(),
                    status.clone(),
                    result.clone(),
                    now.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let replay = part_1;
        let set_params = part_2;
        world
            .call(
                &this,
                "_run_fence_transition",
                Args::new([placement.clone(), attempt.clone()])
                    .with("guard_stale", text("task attempt is stale or cancelled"))
                    .with("lease_first", Val::Bool(false))
                    .with("now", now.clone())
                    .with("replay", replay.clone())
                    .with(
                        "sql",
                        world
                            .look_up(
                                "persistence.sqlite.gateway.hosted_room_driver:_SETTLE_RUNNING_SQL",
                            )
                            .await?,
                    )
                    .with("set_params", set_params.clone())
                    .with("stale", text("task changed during settlement"))
                    .with("allow_expired_lease", allow_expired_lease.clone()),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.settle_stopping_task`
fn sqlite_hosted_room_driver_repository_settle_stopping_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let placement = locals.take("placement");
        let expected_execution_generation = locals.take("expected_execution_generation");
        let expected_cancel_generation = locals.take("expected_cancel_generation");
        let settlement_id = locals.take("settlement_id");
        let status = locals.take("status");
        let result = locals.take("result");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_settlement",
                Args::new([
                    settlement_id.clone(),
                    status.clone(),
                    result.clone(),
                    now.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let replay = part_1;
        let set_params = part_2;
        world.call(&this, "_transition", Args::new([placement.clone(), identity.clone()]).with("lease", lease.clone()).with("lease_first", Val::Bool(false)).with("now", now.clone()).with("replay", replay.clone()).with("sql", world.look_up("persistence.sqlite.gateway.hosted_room_driver:_SETTLE_STOPPING_SQL").await?).with("set_params", set_params.clone()).with("fence_params", Val::tuple([expected_execution_generation.clone(), expected_cancel_generation.clone()])).with("stale", text("task completion lost the stop race"))).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.resolve_indeterminate_task`
fn sqlite_hosted_room_driver_repository_resolve_indeterminate_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let placement = locals.take("placement");
        let expected_execution_generation = locals.take("expected_execution_generation");
        let expected_cancel_generation = locals.take("expected_cancel_generation");
        let settlement_id = locals.take("settlement_id");
        let status = locals.take("status");
        let result = locals.take("result");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_settlement",
                Args::new([
                    settlement_id.clone(),
                    status.clone(),
                    result.clone(),
                    now.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let replay = part_1;
        let set_params = part_2;
        world
            .call(
                &this,
                "_generation_transition",
                Args::new([
                    placement.clone(),
                    identity.clone(),
                    lease.clone(),
                    text("resolve"),
                    expected_execution_generation.clone(),
                    expected_cancel_generation.clone(),
                ])
                .with("now", now.clone())
                .with("replay", replay.clone())
                .with("set_params", set_params.clone()),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.resolve_indeterminate_cancellation`
fn sqlite_hosted_room_driver_repository_resolve_indeterminate_cancellation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let placement = locals.take("placement");
        let expected_execution_generation = locals.take("expected_execution_generation");
        let expected_cancel_generation = locals.take("expected_cancel_generation");
        let cancel_id = locals.take("cancel_id");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        world
            .call(
                &this,
                "_generation_transition",
                Args::new([
                    placement.clone(),
                    identity.clone(),
                    lease.clone(),
                    text("resolve_cancel"),
                    expected_execution_generation.clone(),
                    expected_cancel_generation.clone(),
                ])
                .with("now", now.clone())
                .with(
                    "replay",
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_driver:_cancel_replay",
                        Args::new([cancel_id.clone()]),
                    )
                    .await?,
                )
                .with(
                    "set_params",
                    Val::tuple([
                        op(world, Op::Add, &expected_cancel_generation, &Val::Int(1)).await?,
                        cancel_id.clone(),
                        now.clone(),
                        now.clone(),
                    ]),
                ),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_indeterminate_task`
fn sqlite_hosted_room_driver_repository_requeue_indeterminate_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let placement = locals.take("placement");
        let expected_execution_generation = locals.take("expected_execution_generation");
        let expected_cancel_generation = locals.take("expected_cancel_generation");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        world
            .call(
                &this,
                "_generation_transition",
                Args::new([
                    placement.clone(),
                    identity.clone(),
                    lease.clone(),
                    text("requeue"),
                    expected_execution_generation.clone(),
                    expected_cancel_generation.clone(),
                ])
                .with("now", now.clone())
                .with("set_params", Val::tuple([now.clone()])),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.defer_indeterminate_task`
fn sqlite_hosted_room_driver_repository_defer_indeterminate_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let placement = locals.take("placement");
        let expected_execution_generation = locals.take("expected_execution_generation");
        let expected_cancel_generation = locals.take("expected_cancel_generation");
        let reason = locals.take("reason");
        let now = locals.take("now");
        world
            .call(
                &this,
                "_defer",
                Args::new([
                    placement.clone(),
                    identity.clone(),
                    lease.clone(),
                    text("defer"),
                    expected_execution_generation.clone(),
                    expected_cancel_generation.clone(),
                ])
                .with("reason", reason.clone())
                .with("now", now.clone()),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.defer_unconfirmed_stop`
fn sqlite_hosted_room_driver_repository_defer_unconfirmed_stop(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let placement = locals.take("placement");
        let expected_execution_generation = locals.take("expected_execution_generation");
        let expected_cancel_generation = locals.take("expected_cancel_generation");
        let reason = locals.take("reason");
        let now = locals.take("now");
        world
            .call(
                &this,
                "_defer",
                Args::new([
                    placement.clone(),
                    identity.clone(),
                    lease.clone(),
                    text("defer_stopping"),
                    expected_execution_generation.clone(),
                    expected_cancel_generation.clone(),
                ])
                .with("reason", reason.clone())
                .with("now", now.clone()),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._defer`
fn sqlite_hosted_room_driver_repository_defer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let name = locals.take("name");
        let expected_execution_generation = locals.shared("expected_execution_generation");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        let reason = locals.take("reason");
        let mut now = locals.take("now");
        let result_json = Shared::of(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:compact_json",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("reason"), reason.clone());
                    new_1.put(text("retryable"), Val::Bool(true));
                    new_1.done()
                }]),
            )
            .await?,
        );
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        let replay = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._defer.<locals>.replay", &[], sqlite_hosted_room_driver_repository_defer_replay, vec![Param { name: "row", kind: "", default: None }], &[("expected_cancel_generation", &expected_cancel_generation), ("expected_execution_generation", &expected_execution_generation), ("result_json", &result_json)]);
        world
            .call(
                &this,
                "_generation_transition",
                Args::new([
                    placement.clone(),
                    identity.clone(),
                    lease.clone(),
                    name.clone(),
                    expected_execution_generation.get(),
                    expected_cancel_generation.get(),
                ])
                .with("now", now.clone())
                .with("replay", replay.clone())
                .with(
                    "set_params",
                    Val::tuple([result_json.get(), now.clone(), now.clone()]),
                ),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._defer.<locals>.replay`
fn sqlite_hosted_room_driver_repository_defer_replay(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        let expected_execution_generation = locals.shared("expected_execution_generation");
        let result_json = locals.shared("result_json");
        let deferred = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_generations_match",
            Args::new([
                row.clone(),
                text("deferred"),
                expected_execution_generation.get(),
                expected_cancel_generation.get(),
            ]),
        )
        .await?;
        Ok(
            if world.is_true(&deferred).await?
                && (equal(
                    world,
                    &item(world, &row, &text("result_json")).await?,
                    &result_json.get(),
                )
                .await?)
            {
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
                    Args::new([row.clone()]).with("idempotent", Val::Bool(true)),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_deferred_task`
fn sqlite_hosted_room_driver_repository_requeue_deferred_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let placement = locals.take("placement");
        let expected_execution_generation = locals.take("expected_execution_generation");
        let expected_cancel_generation = locals.take("expected_cancel_generation");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        world
            .call(
                &this,
                "_generation_transition",
                Args::new([
                    placement.clone(),
                    identity.clone(),
                    lease.clone(),
                    text("requeue_deferred"),
                    expected_execution_generation.clone(),
                    expected_cancel_generation.clone(),
                ])
                .with("now", now.clone())
                .with("set_params", Val::tuple([now.clone()])),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.reopen_deferred_task`
fn sqlite_hosted_room_driver_repository_reopen_deferred_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let lease = locals.take("lease");
        let placement = locals.take("placement");
        let expected_execution_generation = locals.take("expected_execution_generation");
        let expected_cancel_generation = locals.take("expected_cancel_generation");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        world
            .call(
                &this,
                "_generation_transition",
                Args::new([
                    placement.clone(),
                    identity.clone(),
                    lease.clone(),
                    text("reopen_deferred"),
                    expected_execution_generation.clone(),
                    expected_cancel_generation.clone(),
                ])
                .with("now", now.clone())
                .with(
                    "set_params",
                    Val::tuple([now.clone(), now.clone(), now.clone()]),
                ),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_not_admitted_task`
fn sqlite_hosted_room_driver_repository_requeue_not_admitted_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attempt = locals.shared("attempt");
        let placement = locals.take("placement");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        let replay = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_not_admitted_task.<locals>.replay", &[], sqlite_hosted_room_driver_repository_requeue_not_admitted_task_replay, vec![Param { name: "row", kind: "", default: None }], &[("attempt", &attempt)]);
        world.call(&this, "_run_fence_transition", Args::new([placement.clone(), attempt.get()]).with("guard_stale", text("not-admitted task attempt lost its fence")).with("lease_generation", world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_not_admitted_task.<locals>.<lambda>", &[], sqlite_hosted_room_driver_repository_requeue_not_admitted_task_lambda, vec![Param { name: "value", kind: "", default: None }], &[])).with("now", now.clone()).with("replay", replay.clone()).with("sql", world.look_up("persistence.sqlite.gateway.hosted_room_driver:_REQUEUE_RUNNING_SQL").await?).with("set_params", Val::tuple([now.clone()])).with("stale", text("not-admitted task changed during requeue"))).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_not_admitted_task.<locals>.replay`
fn sqlite_hosted_room_driver_repository_requeue_not_admitted_task_replay(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let attempt = locals.shared("attempt");
        let requeued = {
            let first_1 = call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_generations_match",
                Args::new([
                    row.clone(),
                    text("queued"),
                    world.get(&attempt.get(), "execution_generation").await?,
                    world.get(&attempt.get(), "cancel_generation").await?,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &Val::tuple([
                            item(world, &row, &text("run_gateway_id")).await?,
                            item(world, &row, &text("run_process_generation")).await?,
                            item(world, &row, &text("run_lease_generation")).await?,
                        ]),
                        &Val::tuple([Val::None, Val::None, Val::None]),
                    )
                    .await?,
                )
            } else {
                first_1
            }
        };
        Ok(if world.is_true(&requeued).await? {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
                Args::new([row.clone()]).with("idempotent", Val::Bool(true)),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_not_admitted_task.<locals>.<lambda>`
fn sqlite_hosted_room_driver_repository_requeue_not_admitted_task_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(call(
            world,
            "builtins:int",
            Args::new([{
                let first_1 = value.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.cancel_task`
fn sqlite_hosted_room_driver_repository_cancel_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let placement = locals.take("placement");
        let cancel_id = locals.take("cancel_id");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        let guard = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.cancel_task.<locals>.guard", &[], sqlite_hosted_room_driver_repository_cancel_task_guard, vec![Param { name: "row", kind: "", default: None }], &[("expected_cancel_generation", &expected_cancel_generation)]);
        world
            .call(
                &this,
                "_transition",
                Args::new([placement.clone(), identity.clone()])
                    .with("now", now.clone())
                    .with(
                        "replay",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_driver:_cancel_replay",
                            Args::new([cancel_id.clone()]),
                        )
                        .await?,
                    )
                    .with("guard", guard.clone())
                    .with(
                        "sql",
                        world
                            .look_up(
                                "persistence.sqlite.gateway.hosted_room_driver:_CANCEL_QUEUED_SQL",
                            )
                            .await?,
                    )
                    .with(
                        "set_params",
                        Val::tuple([
                            op(
                                world,
                                Op::Add,
                                &expected_cancel_generation.get(),
                                &Val::Int(1),
                            )
                            .await?,
                            cancel_id.clone(),
                            now.clone(),
                            now.clone(),
                        ]),
                    )
                    .with(
                        "fence_params",
                        Val::tuple([expected_cancel_generation.get()]),
                    )
                    .with("stale", text("task changed during cancellation")),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.cancel_task.<locals>.guard`
fn sqlite_hosted_room_driver_repository_cancel_task_guard(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        if contains(
            world,
            &world
                .look_up("persistence.sqlite.gateway.hosted_room_driver:TERMINAL_STATUSES")
                .await?,
            &item(world, &row, &text("status")).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:InvalidTaskTransitionError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("cannot cancel task in state '");
                        shown_1 +=
                            &shown(world, &item(world, &row, &text("status")).await?, ' ', "")
                                .await?;
                        shown_1.push_str("'");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &set(world, vec![text("queued"), text("deferred")]).await?,
            &item(world, &row, &text("status")).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:InvalidTaskTransitionError",
                    Args::new([text(
                        "running work requires acknowledged two-phase cancellation",
                    )]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_cancel_generation",
            Args::new([row.clone(), expected_cancel_generation.get()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.begin_task_cancel`
fn sqlite_hosted_room_driver_repository_begin_task_cancel(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let placement = locals.take("placement");
        let cancel_id = locals.take("cancel_id");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        let guard = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.begin_task_cancel.<locals>.guard", &[], sqlite_hosted_room_driver_repository_begin_task_cancel_guard, vec![Param { name: "row", kind: "", default: None }], &[("expected_cancel_generation", &expected_cancel_generation)]);
        world
            .call(
                &this,
                "_transition",
                Args::new([placement.clone(), identity.clone()])
                    .with("now", now.clone())
                    .with(
                        "replay",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_driver:_cancel_replay",
                            Args::new([cancel_id.clone(), text("stopping")]),
                        )
                        .await?,
                    )
                    .with("guard", guard.clone())
                    .with(
                        "sql",
                        world
                            .look_up(
                                "persistence.sqlite.gateway.hosted_room_driver:_BEGIN_STOP_SQL",
                            )
                            .await?,
                    )
                    .with(
                        "set_params",
                        Val::tuple([
                            op(
                                world,
                                Op::Add,
                                &expected_cancel_generation.get(),
                                &Val::Int(1),
                            )
                            .await?,
                            cancel_id.clone(),
                            now.clone(),
                        ]),
                    )
                    .with(
                        "fence_params",
                        Val::tuple([expected_cancel_generation.get()]),
                    )
                    .with("stale", text("task changed during stop request")),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.begin_task_cancel.<locals>.guard`
fn sqlite_hosted_room_driver_repository_begin_task_cancel_guard(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        if (contains(
            world,
            &world
                .look_up("persistence.sqlite.gateway.hosted_room_driver:TERMINAL_STATUSES")
                .await?,
            &item(world, &row, &text("status")).await?,
        )
        .await?)
            || (equal(
                world,
                &item(world, &row, &text("status")).await?,
                &text("queued"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:InvalidTaskTransitionError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("cannot request remote stop in state '");
                        shown_1 +=
                            &shown(world, &item(world, &row, &text("status")).await?, ' ', "")
                                .await?;
                        shown_1.push_str("'");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_cancel_generation",
            Args::new([row.clone(), expected_cancel_generation.get()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.complete_task_cancel`
fn sqlite_hosted_room_driver_repository_complete_task_cancel(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let placement = locals.take("placement");
        let cancel_id = locals.shared("cancel_id");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        let mut now = locals.take("now");
        now = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:clock",
            Args::new([now.clone()]),
        )
        .await?;
        let guard = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.complete_task_cancel.<locals>.guard", &[], sqlite_hosted_room_driver_repository_complete_task_cancel_guard, vec![Param { name: "row", kind: "", default: None }], &[("cancel_id", &cancel_id), ("expected_cancel_generation", &expected_cancel_generation)]);
        world
            .call(
                &this,
                "_transition",
                Args::new([placement.clone(), identity.clone()])
                    .with("now", now.clone())
                    .with(
                        "replay",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_driver:_cancel_replay",
                            Args::new([cancel_id.get()]),
                        )
                        .await?,
                    )
                    .with("guard", guard.clone())
                    .with(
                        "sql",
                        world
                            .look_up(
                                "persistence.sqlite.gateway.hosted_room_driver:_COMPLETE_STOP_SQL",
                            )
                            .await?,
                    )
                    .with("set_params", Val::tuple([now.clone(), now.clone()]))
                    .with(
                        "fence_params",
                        Val::tuple([cancel_id.get(), expected_cancel_generation.get()]),
                    )
                    .with("stale", text("task changed during stop acknowledgement")),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.complete_task_cancel.<locals>.guard`
fn sqlite_hosted_room_driver_repository_complete_task_cancel_guard(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let cancel_id = locals.shared("cancel_id");
        let expected_cancel_generation = locals.shared("expected_cancel_generation");
        if !equal(
            world,
            &Val::tuple([
                item(world, &row, &text("status")).await?,
                item(world, &row, &text("cancel_id")).await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("cancel_generation")).await?]),
                )
                .await?,
            ]),
            &Val::tuple([
                text("stopping"),
                cancel_id.get(),
                expected_cancel_generation.get(),
            ]),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:StaleTaskError",
                    Args::new([text("task stop acknowledgement is stale")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.mark_attempt_indeterminate`
fn sqlite_hosted_room_driver_repository_mark_attempt_indeterminate(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attempt = locals.shared("attempt");
        let lease = locals.shared("lease");
        let placement = locals.take("placement");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let identity = Shared::of(world.get(&attempt.get(), "identity").await?);
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.mark_attempt_indeterminate.<locals>._txn", &[], sqlite_hosted_room_driver_repository_mark_attempt_indeterminate_txn, vec![Param { name: "conn", kind: "", default: None }], &[("attempt", &attempt), ("identity", &identity), ("lease", &lease), ("now", &now)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_write",
                    Args::new([placement.clone(), txn.clone()]).with("immediate", Val::Bool(true)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.mark_attempt_indeterminate.<locals>._txn`
fn sqlite_hosted_room_driver_repository_mark_attempt_indeterminate_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attempt = locals.shared("attempt");
        let identity = locals.shared("identity");
        let lease = locals.shared("lease");
        let now = locals.shared("now");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_active_lease",
            Args::new([conn.clone(), lease.get()]).with("now", now.get()),
        )
        .await?;
        let row = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_load_task",
            Args::new([conn.clone(), identity.get()]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_driver:_generations_match",
                    Args::new([
                        row.clone(),
                        text("running"),
                        world.get(&attempt.get(), "execution_generation").await?,
                        world.get(&attempt.get(), "cancel_generation").await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_driver:_generation_update",
                        Args::new([
                            text("status='indeterminate', indeterminate_at=?, updated_at=?"),
                            text("running"),
                        ]),
                    )
                    .await?,
                    Val::tuple([
                        now.get(),
                        now.get(),
                        world.get(&identity.get(), "room_id").await?,
                        world.get(&identity.get(), "task_id").await?,
                        world.get(&attempt.get(), "execution_generation").await?,
                        world.get(&attempt.get(), "cancel_generation").await?,
                    ]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:capture_transition_locked",
            Args::new([conn.clone(), world.get(&lease.get(), "room_id").await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.recover_room`
fn sqlite_hosted_room_driver_repository_recover_room(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lease = locals.shared("lease");
        let placement = locals.take("placement");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let foreign_running = Shared::of({
            let mut shown_1 = String::new();
            shown_1.push_str("room_id=? AND status='running' AND NOT (");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_room_driver:_RUN_FENCE")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        });
        let fence = Shared::of(Val::tuple({
            let mut all_2 = Vec::new();
            all_2.push(world.get(&lease.get(), "room_id").await?);
            all_2.extend(
                world
                    .items(
                        &call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_driver:_run_fence",
                            Args::new([lease.get()]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_2
        }));
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.recover_room.<locals>._txn", &[], sqlite_hosted_room_driver_repository_recover_room_txn, vec![Param { name: "conn", kind: "", default: None }], &[("fence", &fence), ("foreign_running", &foreign_running), ("lease", &lease), ("now", &now)]);
        let scope_3 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.recover_room.<locals>._txn`
fn sqlite_hosted_room_driver_repository_recover_room_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let fence = locals.shared("fence");
        let foreign_running = locals.shared("foreign_running");
        let lease = locals.shared("lease");
        let now = locals.shared("now");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_require_active_lease",
            Args::new([conn.clone(), lease.get()]).with("now", now.get()),
        )
        .await?;
        let stale_rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT * FROM hosted_room_driver_tasks WHERE ");
shown_1 += &shown(world, &foreign_running.get(), ' ', "").await?;
shown_1.push_str(" ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_ORDER").await?, ' ', "").await?;
Val::from(shown_1) }, fence.get()])).await?, "fetchall", Args::default()).await?;
        if world.is_true(&stale_rows).await? {
            world.call(&conn, "execute", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("UPDATE hosted_room_driver_tasks SET status='indeterminate', indeterminate_at=?, updated_at=?\n                        WHERE ");
shown_2 += &shown(world, &foreign_running.get(), ' ', "").await?;
Val::from(shown_2) }, Val::tuple({ let mut all_3 = Vec::new();
all_3.push(now.get());
all_3.push(now.get());
all_3.extend(world.items(&fence.get()).await?);
all_3 })])).await?;
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:capture_transition_locked",
            Args::new([conn.clone(), world.get(&lease.get(), "room_id").await?]),
        )
        .await?;
        let [part_10, part_11] = unpack(world, &world.iterator(&list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &Val::tuple([text("queued"), text("indeterminate")])).await?;
while let Some(thing_6) = each_5.next(world).await? {
let status = thing_6;
all_4.push(call(world, "builtins:tuple", Args::new([list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &call(world, "persistence.sqlite.gateway.hosted_room_driver:_tasks_in_order", Args::new([conn.clone(), world.get(&lease.get(), "room_id").await?, status.clone()])).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row = thing_9;
all_7.push(call(world, "persistence.sqlite.gateway.hosted_room_driver:_task_identity_from_row", Args::new([row.clone()])).await?);
}
all_7 })])).await?);
}
all_4 })).await?).await?;
        let queued = part_10;
        let indeterminate = part_11;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:RoomRecovery",
            Args::default()
                .with("queued", queued.clone())
                .with("indeterminate", indeterminate.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.prune_published_terminal_tasks`
fn sqlite_hosted_room_driver_repository_prune_published_terminal_tasks(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let now = locals.shared("now");
        let retention_seconds = locals.shared("retention_seconds");
        let retain = locals.shared("retain");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.prune_published_terminal_tasks.<locals>._txn", &[], sqlite_hosted_room_driver_repository_prune_published_terminal_tasks_txn, vec![Param { name: "conn", kind: "", default: None }], &[("now", &now), ("retain", &retain), ("retention_seconds", &retention_seconds), ("room_id", &room_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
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

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.prune_published_terminal_tasks.<locals>._txn`
fn sqlite_hosted_room_driver_repository_prune_published_terminal_tasks_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.shared("now");
        let retain = locals.shared("retain");
        let retention_seconds = locals.shared("retention_seconds");
        let room_id = locals.shared("room_id");
        let publications = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='table' AND name='hosted_room_policy_publications'")])).await?, "fetchone", Args::default()).await?;
        if publications.is_none() {
            return Ok(Val::Int(0));
        }
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT t.task_id, t.terminal_at FROM hosted_room_driver_tasks t\n                    WHERE t.room_id=? AND t.status IN ('settled', 'failed', 'cancelled')\n                      AND EXISTS (SELECT 1 FROM hosted_room_policy_publications p\n                                  WHERE p.room_id=t.room_id AND p.task_id=t.task_id\n                                    AND p.kind IN ('turn.settled', 'turn.failed', 'turn.cancelled'))\n                    ORDER BY t.terminal_at DESC, t.task_id ASC"), Val::tuple([room_id.get()])])).await?, "fetchall", Args::default()).await?;
        let cutoff = op(
            world,
            Op::Sub,
            &now.get(),
            &call(
                world,
                "builtins:float",
                Args::new([retention_seconds.get()]),
            )
            .await?,
        )
        .await?;
        let candidates = item(
            world,
            &list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([rows.clone()])).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let index = part_4;
                    let row = part_5;
                    if !((ordered(world, &index, &retain.get(), std::cmp::Ordering::is_ge).await?)
                        || ((!item(world, &row, &text("terminal_at")).await?.is_none())
                            && (ordered(
                                world,
                                &call(
                                    world,
                                    "builtins:float",
                                    Args::new([item(world, &row, &text("terminal_at")).await?]),
                                )
                                .await?,
                                &cutoff,
                                std::cmp::Ordering::is_le,
                            )
                            .await?)))
                    {
                        continue;
                    }
                    all_1.push(
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("task_id")).await?]),
                        )
                        .await?,
                    );
                }
                all_1
            }),
            &slice(
                world,
                Val::None,
                world
                    .look_up("persistence.sqlite.gateway.hosted_room_driver:MAX_TASK_PRUNE_BATCH")
                    .await?,
                Val::None,
            )
            .await?,
        )
        .await?;
        if !world.is_true(&candidates).await? {
            return Ok(Val::Int(0));
        }
        let deleted = world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str(
                            "DELETE FROM hosted_room_driver_tasks WHERE room_id=? AND task_id IN (",
                        );
                        shown_6 += &shown(
                            world,
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([op(
                                        world,
                                        Op::Mul,
                                        &text("?"),
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([candidates.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(")");
                        Val::from(shown_6)
                    },
                    Val::tuple({
                        let mut all_7 = Vec::new();
                        all_7.push(room_id.get());
                        all_7.extend(world.items(&candidates).await?);
                        all_7
                    }),
                ]),
            )
            .await?;
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(0),
                call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&deleted, "rowcount").await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task`
fn sqlite_hosted_room_driver_repository_get_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.shared("identity");
        let placement = locals.take("placement");
        let read = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task.<locals>._read", &[], sqlite_hosted_room_driver_repository_get_task_read, vec![Param { name: "conn", kind: "", default: None }], &[("identity", &identity)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_read",
                        Args::new([placement.clone(), read.clone()]),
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

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task.<locals>._read`
fn sqlite_hosted_room_driver_repository_get_task_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let identity = locals.shared("identity");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
            Args::new([call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_load_task",
                Args::new([conn.clone(), identity.get()]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.list_tasks`
fn sqlite_hosted_room_driver_repository_list_tasks(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let status = locals.shared("status");
        let read = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.list_tasks.<locals>._read", &[], sqlite_hosted_room_driver_repository_list_tasks_read, vec![Param { name: "conn", kind: "", default: None }], &[("room_id", &room_id), ("status", &status)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_read",
                        Args::new([placement.clone(), read.clone()]),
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

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.list_tasks.<locals>._read`
fn sqlite_hosted_room_driver_repository_list_tasks_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.shared("room_id");
        let status = locals.shared("status");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_driver:_tasks_in_order",
                        Args::new([conn.clone(), room_id.get(), status.get()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_task_summary`
fn sqlite_hosted_room_driver_repository_room_task_summary(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let statuses = locals.shared("statuses");
        statuses.set(call(world, "builtins:tuple", Args::new([statuses.get()])).await?);
        let read = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_task_summary.<locals>._read", &[], sqlite_hosted_room_driver_repository_room_task_summary_read, vec![Param { name: "conn", kind: "", default: None }], &[("room_id", &room_id), ("statuses", &statuses)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_read",
                        Args::new([placement.clone(), read.clone()]),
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

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_task_summary.<locals>._read`
fn sqlite_hosted_room_driver_repository_room_task_summary_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.shared("room_id");
        let statuses = locals.shared("statuses");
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
        let mut counts = Val::None;
        let mut rows = Val::None;
        let done_1 = block(async {
counts = { let new_2 = NewDict::default();
let mut each_3 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT status, COUNT(*) FROM hosted_room_driver_tasks WHERE room_id=? GROUP BY status"), Val::tuple([room_id.get()])])).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let [part_5, part_6] = unpack(world, &thing_4).await?;
let status = part_5;
let count = part_6;
new_2.put(call(world, "builtins:str", Args::new([status.clone()])).await?, call(world, "builtins:int", Args::new([count.clone()])).await?);
}
new_2.done() };
rows = if world.is_true(&statuses.get()).await? { world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SELECT * FROM hosted_room_driver_tasks\n                        WHERE room_id=? AND status IN (");
shown_7 += &shown(world, &world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([statuses.get()])).await?).await?])).await?, ' ', "").await?;
shown_7.push_str(") ");
shown_7 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_driver:_TASK_ORDER").await?, ' ', "").await?;
Val::from(shown_7) }, Val::tuple({ let mut all_8 = Vec::new();
all_8.push(room_id.get());
all_8.extend(world.items(&statuses.get()).await?);
all_8 })])).await?, "fetchall", Args::default()).await? } else { list(vec![]) };
Ok(Flow::Next)
}).await;
        block(async {
            if world.is_true(&began).await? {
                world.call(&conn, "rollback", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::tuple([
            counts.clone(),
            call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(world, &rows).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let row = thing_12;
                        all_10.push(
                            call(
                                world,
                                "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
                                Args::new([row.clone()]),
                            )
                            .await?,
                        );
                    }
                    all_10
                })]),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_change_rows`
fn sqlite_hosted_room_driver_repository_room_change_rows(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let statuses = locals.shared("statuses");
        statuses.set(call(world, "builtins:tuple", Args::new([statuses.get()])).await?);
        let read = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_change_rows.<locals>._read", &[], sqlite_hosted_room_driver_repository_room_change_rows_read, vec![Param { name: "conn", kind: "", default: None }], &[("statuses", &statuses)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if world.is_true(&world.get(&this, "_read_only").await?).await? {
if (equal(world, &placement, &text("shared")).await?) && !(world.is_true(&world.call(&world.call(&world.get(&this, "_bare_files").await?, "path", Args::new([placement.clone()])).await?, "is_file", Args::default()).await?).await?) {
return Ok(Flow::Return(NewDict::default().done()));
}
if !(world.is_true(&world.call(&world.get(&this, "_bare_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_change_rows.<locals>.<lambda>", &[], sqlite_hosted_room_driver_repository_room_change_rows_lambda, vec![Param { name: "conn", kind: "", default: None }], &[])])).await?).await?) {
return Ok(Flow::Return(NewDict::default().done()));
}
}
return Ok(Flow::Return(world.call(&world.get(&this, "_room_files").await?, "_hosted_read", Args::new([placement.clone(), read.clone()])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_change_rows.<locals>._read`
fn sqlite_hosted_room_driver_repository_room_change_rows_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let statuses = locals.shared("statuses");
        let tables = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type='table' AND name IN ('hosted_rooms', 'hosted_room_driver_tasks')")])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &row, &Val::Int(0)).await?);
}
all_1 }).await?;
        if !contains(world, &tables, &text("hosted_rooms")).await? {
            return Ok(NewDict::default().done());
        }
        let rooms = world.call(&world.call(&conn, "execute", Args::new([text("SELECT room_id, next_seq, revision FROM hosted_rooms WHERE disbanded_at IS NULL")])).await?, "fetchall", Args::default()).await?;
        if !contains(world, &tables, &text("hosted_room_driver_tasks")).await? {
            return Ok({
                let new_4 = NewDict::default();
                let mut each_5 = Each::of(world, &rooms).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8, part_9] = unpack(world, &thing_6).await?;
                    let room_id = part_7;
                    let next_seq = part_8;
                    let revision = part_9;
                    new_4.put(
                        room_id.clone(),
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_driver:RoomChangeRows",
                            Args::new([next_seq.clone(), revision.clone(), Val::tuple([])]),
                        )
                        .await?,
                    );
                }
                new_4.done()
            });
        }
        let query = {
            let mut shown_10 = String::new();
            shown_10.push_str("SELECT task_id, status, execution_generation, cancel_generation FROM hosted_room_driver_tasks\n                        WHERE room_id=? AND status IN (");
            shown_10 += &shown(
                world,
                &world
                    .call(
                        &text(","),
                        "join",
                        Args::new([op(
                            world,
                            Op::Mul,
                            &text("?"),
                            &call(world, "builtins:len", Args::new([statuses.get()])).await?,
                        )
                        .await?]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_10.push_str(")");
            Val::from(shown_10)
        };
        Ok({
            let new_11 = NewDict::default();
            let mut each_12 = Each::of(world, &rooms).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15, part_16] = unpack(world, &thing_13).await?;
                let room_id = part_14;
                let next_seq = part_15;
                let revision = part_16;
                new_11.put(
                    room_id.clone(),
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_driver:RoomChangeRows",
                        Args::new([
                            next_seq.clone(),
                            revision.clone(),
                            call(
                                world,
                                "builtins:tuple",
                                Args::new([call(
                                    world,
                                    "builtins:sorted",
                                    Args::new([list({
                                        let mut all_17 = Vec::new();
                                        let mut each_18 = Each::of(
                                            world,
                                            &world
                                                .call(
                                                    &conn,
                                                    "execute",
                                                    Args::new([
                                                        query.clone(),
                                                        Val::tuple({
                                                            let mut all_20 = Vec::new();
                                                            all_20.push(room_id.clone());
                                                            all_20.extend(
                                                                world
                                                                    .items(&statuses.get())
                                                                    .await?,
                                                            );
                                                            all_20
                                                        }),
                                                    ]),
                                                )
                                                .await?,
                                        )
                                        .await?;
                                        while let Some(thing_19) = each_18.next(world).await? {
                                            let row = thing_19;
                                            all_17.push(
                                                call(
                                                    world,
                                                    "builtins:tuple",
                                                    Args::new([row.clone()]),
                                                )
                                                .await?,
                                            );
                                        }
                                        all_17
                                    })]),
                                )
                                .await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                );
            }
            new_11.done()
        })
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_change_rows.<locals>.<lambda>`
fn sqlite_hosted_room_driver_repository_room_change_rows_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok(call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:table_exists",
            Args::new([conn.clone(), text("hosted_rooms")]),
        )
        .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task_for_turn`
fn sqlite_hosted_room_driver_repository_get_task_for_turn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.shared("identity");
        let placement = locals.take("placement");
        let read = world.closure("persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task_for_turn.<locals>._read", &[], sqlite_hosted_room_driver_repository_get_task_for_turn_read, vec![Param { name: "conn", kind: "", default: None }], &[("identity", &identity)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_driver:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_read",
                        Args::new([placement.clone(), read.clone()]),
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

/// `persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task_for_turn.<locals>._read`
fn sqlite_hosted_room_driver_repository_get_task_for_turn_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let identity = locals.shared("identity");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM hosted_room_driver_tasks\n                   WHERE room_id=? AND thread_id=? AND turn_id=?"), Val::tuple([world.get(&identity.get(), "room_id").await?, world.get(&identity.get(), "thread_id").await?, world.get(&identity.get(), "turn_id").await?])])).await?, "fetchone", Args::default()).await?;
        Ok(if !row.is_none() {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
                Args::new([row.clone()]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_task_update",
        task_update
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_generation_update",
        generation_update
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_create_task_table",
        create_task_table
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_initialize_schema",
        initialize_schema
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_validate_schema",
        validate_schema
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_schema_objects_exist",
        schema_objects_exist
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_migrate_task_status_constraint",
        migrate_task_status_constraint
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_schema_ready",
        schema_ready
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_initialize_store",
        initialize_store
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_lease_from_row",
        lease_from_row
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_task_identity_from_row",
        task_identity_from_row
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_optional",
        optional
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_optional.<locals>.<lambda>",
        optional_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_task_from_row",
        task_from_row
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_task_from_row.<locals>.<lambda>",
        task_from_row_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_load_task",
        load_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_tasks_in_order",
        tasks_in_order
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_load_active_room",
        load_active_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_require_room_authority",
        require_room_authority
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_run_fence",
        run_fence
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_lease_row_matches",
        lease_row_matches
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_require_active_lease",
        require_active_lease
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_settlement",
        settlement
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_settlement.<locals>.replay",
        settlement_replay
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_cancel_replay",
        cancel_replay
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_cancel_replay.<locals>.<lambda>",
        cancel_replay_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_generations_match",
        generations_match
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:_require_cancel_generation",
        require_cancel_generation
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.__init__",
        sqlite_hosted_room_driver_repository_init
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._transition",
        sqlite_hosted_room_driver_repository_transition
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._transition.<locals>._txn",
        sqlite_hosted_room_driver_repository_transition_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._generation_transition",
        sqlite_hosted_room_driver_repository_generation_transition
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._generation_transition.<locals>.guard",
        sqlite_hosted_room_driver_repository_generation_transition_guard
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._run_fence_transition",
        sqlite_hosted_room_driver_repository_run_fence_transition
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._run_fence_transition.<locals>.guard",
        sqlite_hosted_room_driver_repository_run_fence_transition_guard
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.acquire_lease",
        sqlite_hosted_room_driver_repository_acquire_lease
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.acquire_lease.<locals>._txn",
        sqlite_hosted_room_driver_repository_acquire_lease_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.renew_lease",
        sqlite_hosted_room_driver_repository_renew_lease
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.renew_lease.<locals>._txn",
        sqlite_hosted_room_driver_repository_renew_lease_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.release_lease",
        sqlite_hosted_room_driver_repository_release_lease
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.release_lease.<locals>._txn",
        sqlite_hosted_room_driver_repository_release_lease_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.admit_task",
        sqlite_hosted_room_driver_repository_admit_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.admit_task.<locals>._txn",
        sqlite_hosted_room_driver_repository_admit_task_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.start_task",
        sqlite_hosted_room_driver_repository_start_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.start_task.<locals>._txn",
        sqlite_hosted_room_driver_repository_start_task_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.settle_task",
        sqlite_hosted_room_driver_repository_settle_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.settle_stopping_task",
        sqlite_hosted_room_driver_repository_settle_stopping_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.resolve_indeterminate_task",
        sqlite_hosted_room_driver_repository_resolve_indeterminate_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.resolve_indeterminate_cancellation",
        sqlite_hosted_room_driver_repository_resolve_indeterminate_cancellation
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_indeterminate_task",
        sqlite_hosted_room_driver_repository_requeue_indeterminate_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.defer_indeterminate_task",
        sqlite_hosted_room_driver_repository_defer_indeterminate_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.defer_unconfirmed_stop",
        sqlite_hosted_room_driver_repository_defer_unconfirmed_stop
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._defer",
        sqlite_hosted_room_driver_repository_defer
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository._defer.<locals>.replay",
        sqlite_hosted_room_driver_repository_defer_replay
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_deferred_task",
        sqlite_hosted_room_driver_repository_requeue_deferred_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.reopen_deferred_task",
        sqlite_hosted_room_driver_repository_reopen_deferred_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_not_admitted_task",
        sqlite_hosted_room_driver_repository_requeue_not_admitted_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_not_admitted_task.<locals>.replay",
        sqlite_hosted_room_driver_repository_requeue_not_admitted_task_replay
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.requeue_not_admitted_task.<locals>.<lambda>",
        sqlite_hosted_room_driver_repository_requeue_not_admitted_task_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.cancel_task",
        sqlite_hosted_room_driver_repository_cancel_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.cancel_task.<locals>.guard",
        sqlite_hosted_room_driver_repository_cancel_task_guard
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.begin_task_cancel",
        sqlite_hosted_room_driver_repository_begin_task_cancel
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.begin_task_cancel.<locals>.guard",
        sqlite_hosted_room_driver_repository_begin_task_cancel_guard
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.complete_task_cancel",
        sqlite_hosted_room_driver_repository_complete_task_cancel
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.complete_task_cancel.<locals>.guard",
        sqlite_hosted_room_driver_repository_complete_task_cancel_guard
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.mark_attempt_indeterminate",
        sqlite_hosted_room_driver_repository_mark_attempt_indeterminate
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.mark_attempt_indeterminate.<locals>._txn",
        sqlite_hosted_room_driver_repository_mark_attempt_indeterminate_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.recover_room",
        sqlite_hosted_room_driver_repository_recover_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.recover_room.<locals>._txn",
        sqlite_hosted_room_driver_repository_recover_room_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.prune_published_terminal_tasks",
        sqlite_hosted_room_driver_repository_prune_published_terminal_tasks
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.prune_published_terminal_tasks.<locals>._txn",
        sqlite_hosted_room_driver_repository_prune_published_terminal_tasks_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task",
        sqlite_hosted_room_driver_repository_get_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task.<locals>._read",
        sqlite_hosted_room_driver_repository_get_task_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.list_tasks",
        sqlite_hosted_room_driver_repository_list_tasks
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.list_tasks.<locals>._read",
        sqlite_hosted_room_driver_repository_list_tasks_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_task_summary",
        sqlite_hosted_room_driver_repository_room_task_summary
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_task_summary.<locals>._read",
        sqlite_hosted_room_driver_repository_room_task_summary_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_change_rows",
        sqlite_hosted_room_driver_repository_room_change_rows
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_change_rows.<locals>._read",
        sqlite_hosted_room_driver_repository_room_change_rows_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.room_change_rows.<locals>.<lambda>",
        sqlite_hosted_room_driver_repository_room_change_rows_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task_for_turn",
        sqlite_hosted_room_driver_repository_get_task_for_turn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_driver:SQLiteHostedRoomDriverRepository.get_task_for_turn.<locals>._read",
        sqlite_hosted_room_driver_repository_get_task_for_turn_read
    ),
];
