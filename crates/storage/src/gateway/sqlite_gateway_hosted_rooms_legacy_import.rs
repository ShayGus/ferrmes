//! `persistence.sqlite.gateway._hosted_rooms_legacy_import` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway._hosted_rooms_legacy_import:source_path`
fn source_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        Ok(
            if equal(
                world,
                &world.get(&db_path, "name").await?,
                &text("shared-state.db"),
            )
            .await?
            {
                world.call(&db_path, "with_name", Args::new([world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:SOURCE_NAME").await?])).await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_legacy_import:settled`
fn settled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_path = locals.take("db_path");
        let source = call(
            world,
            "persistence.sqlite.gateway._hosted_rooms_legacy_import:source_path",
            Args::new([db_path.clone()]),
        )
        .await?;
        if source.is_none()
            || (contains(
                world,
                &world
                    .look_up(
                        "persistence.sqlite.gateway._hosted_rooms_legacy_import:_failed_sources",
                    )
                    .await?,
                &source,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_2 = call(
                world,
                "persistence.sqlite.gateway._hosted_rooms_legacy_import:table_exists",
                Args::new([
                    conn.clone(),
                    world
                        .look_up(
                            "persistence.sqlite.gateway._hosted_rooms_legacy_import:MARKER_TABLE",
                        )
                        .await?,
                ]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT 1 FROM ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:MARKER_TABLE").await?, ' ', "").await?;
shown_1.push_str(" WHERE source=?");
Val::from(shown_1) }, Val::tuple([world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:SOURCE_NAME").await?])])).await?, "fetchone", Args::default()).await?.is_none())
            } else {
                first_2
            }
        })
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_legacy_import:_select_expressions`
fn select_expressions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let legacy = locals.take("legacy");
        let target = locals.take("target");
        let name = locals.take("name");
        let legacy_columns = world
            .look_up("persistence.sqlite.gateway._hosted_rooms_schema:_LEGACY_COLUMNS")
            .await?;
        let defaults = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &legacy_columns).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5, part_6, part_7] = unpack(world, &thing_3).await?;
                let table = part_4;
                let column = part_5;
                let _unused = part_6;
                let default = part_7;
                if !!default.is_none() {
                    continue;
                }
                new_1.put(Val::tuple([table.clone(), column.clone()]), default.clone());
            }
            new_1.done()
        };
        let source_columns = list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(
                world,
                &world
                    .call(
                        &legacy,
                        "execute",
                        Args::new([{
                            let mut shown_11 = String::new();
                            shown_11.push_str("PRAGMA table_info(");
                            shown_11 += &shown(world, &name, ' ', "").await?;
                            shown_11.push_str(")");
                            Val::from(shown_11)
                        }]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let row = thing_10;
                all_8.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &Val::Int(1)).await?]),
                    )
                    .await?,
                );
            }
            all_8
        });
        let target_columns = call(
            world,
            "persistence.sqlite.gateway._hosted_rooms_legacy_import:table_columns",
            Args::new([target.clone(), name.clone()]),
        )
        .await?;
        let pairs = list({
            let mut all_12 = Vec::new();
            let mut each_13 = Each::of(world, &source_columns).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let column = thing_14;
                if !(contains(world, &target_columns, &column).await?) {
                    continue;
                }
                all_12.push(Val::tuple([column.clone(), column.clone()]));
            }
            all_12
        });
        world
            .call(
                &pairs,
                "extend",
                Args::new([list({
                    let mut all_15 = Vec::new();
                    let mut each_16 = Each::of(
                        world,
                        &world.call(&defaults, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        let [part_18, part_19] = unpack(world, &thing_17).await?;
                        let [part_20, part_21] = unpack(world, &part_18).await?;
                        let table = part_20;
                        let column = part_21;
                        let default = part_19;
                        if !((equal(world, &table, &name).await?)
                            && (contains(world, &target_columns, &column).await?)
                            && (!contains(world, &source_columns, &column).await?))
                        {
                            continue;
                        }
                        all_15.push(Val::tuple([column.clone(), default.clone()]));
                    }
                    all_15
                })]),
            )
            .await?;
        Ok(pairs.clone())
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_legacy_import:_copy_rows`
fn copy_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let source = locals.take("source");
        let only = locals.take("only");
        let event_bytes_backfill = world
            .look_up("persistence.sqlite.gateway._hosted_rooms_schema:_EVENT_BYTES_BACKFILL")
            .await?;
        let mut copied_rooms = list(vec![]);
        let existing = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &target,
                        "execute",
                        Args::new([text("SELECT room_id FROM hosted_rooms")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                );
            }
            all_1
        })
        .await?;
        let scope_4 = call(
            world,
            "persistence.sqlite.gateway._hosted_rooms_legacy_import:closing",
            Args::new([call(
                world,
                "sqlite3:connect",
                Args::new([call(
                    world,
                    "persistence.sqlite.gateway._hosted_rooms_legacy_import:read_only_db_uri",
                    Args::new([source.clone()]),
                )
                .await?])
                .with("uri", Val::Bool(true))
                .with("timeout", Val::Int(10)),
            )
            .await?]),
        )
        .await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
let legacy = entered_6;
let names = list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&legacy, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type='table' AND name GLOB 'hosted_room*'")])).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row = thing_9;
all_7.push(call(world, "builtins:str", Args::new([item(world, &row, &Val::Int(0)).await?])).await?);
}
all_7 });
let mut room_index = Val::None;
let mut verb = Val::None;
let mut each_10 = Each::of(world, &call(world, "builtins:sorted", Args::new([names.clone()]).with("key", world.closure("persistence.sqlite.gateway._hosted_rooms_legacy_import:_copy_rows.<locals>.<lambda>", &[], copy_rows_lambda, vec![Param { name: "name", kind: "", default: None }], &[]))).await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let name = thing_11;
if (contains(world, &world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:_SKIP_TABLES").await?, &name).await?) || (equal(world, &name, &world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:MARKER_TABLE").await?).await?) || world.is_true(&world.call(&name, "endswith", Args::new([Val::tuple([text("_next"), text("_migrating")])])).await?).await? {
continue;
}
if !(world.is_true(&call(world, "persistence.sqlite.gateway._hosted_rooms_legacy_import:table_exists", Args::new([target.clone(), name.clone()])).await?).await?) {
world.call(&target, "execute", Args::new([call(world, "builtins:str", Args::new([item(world, &world.call(&world.call(&legacy, "execute", Args::new([text("SELECT sql FROM sqlite_master WHERE type='table' AND name=?"), Val::tuple([name.clone()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?])).await?;
}
let pairs = call(world, "persistence.sqlite.gateway._hosted_rooms_legacy_import:_select_expressions", Args::new([legacy.clone(), target.clone(), name.clone()])).await?;
if !world.is_true(&pairs).await? {
continue;
}
let columns = list({ let mut all_12 = Vec::new();
let mut each_13 = Each::of(world, &pairs).await?;
while let Some(thing_14) = each_13.next(world).await? {
let [part_15, part_16] = unpack(world, &thing_14).await?;
let column = part_15;
let _unused = part_16;
all_12.push(column.clone());
}
all_12 });
let mut rows = world.call(&legacy, "execute", Args::new([{ let mut shown_17 = String::new();
shown_17.push_str("SELECT ");
shown_17 += &shown(world, &world.call(&text(", "), "join", Args::new([list({ let mut all_18 = Vec::new();
let mut each_19 = Each::of(world, &pairs).await?;
while let Some(thing_20) = each_19.next(world).await? {
let [part_21, part_22] = unpack(world, &thing_20).await?;
let _unused = part_21;
let expr = part_22;
all_18.push(expr.clone());
}
all_18 })])).await?, ' ', "").await?;
shown_17.push_str(" FROM ");
shown_17 += &shown(world, &name, ' ', "").await?;
Val::from(shown_17) }])).await?;
if contains(world, &columns, &text("room_id")).await? {
room_index = world.call(&columns, "index", Args::new([text("room_id")])).await?;
rows = world.iterator(&list({ let mut all_23 = Vec::new();
let mut each_24 = Each::of(world, &rows).await?;
while let Some(thing_25) = each_24.next(world).await? {
let row = thing_25;
if !((!contains(world, &existing, &call(world, "builtins:str", Args::new([item(world, &row, &room_index).await?])).await?).await?) && (only.is_none() || (contains(world, &only, &call(world, "builtins:str", Args::new([item(world, &row, &room_index).await?])).await?).await?))) { continue; }
all_23.push(row.clone());
}
all_23 })).await?;
verb = text("INSERT");
} else if !only.is_none() {
continue;
}
else {
verb = text("INSERT OR IGNORE");
}
if equal(world, &name, &text("hosted_rooms")).await? {
rows = call(world, "builtins:list", Args::new([rows.clone()])).await?;
copied_rooms = list({ let mut all_26 = Vec::new();
let mut each_27 = Each::of(world, &rows).await?;
while let Some(thing_28) = each_27.next(world).await? {
let row = thing_28;
all_26.push(call(world, "builtins:str", Args::new([item(world, &row, &room_index).await?])).await?);
}
all_26 });
}
world.call(&target, "executemany", Args::new([{ let mut shown_29 = String::new();
shown_29 += &shown(world, &verb, ' ', "").await?;
shown_29.push_str(" INTO ");
shown_29 += &shown(world, &name, ' ', "").await?;
shown_29.push_str(" (");
shown_29 += &shown(world, &world.call(&text(", "), "join", Args::new([columns.clone()])).await?, ' ', "").await?;
shown_29.push_str(") VALUES (");
shown_29 += &shown(world, &world.call(&text(", "), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([columns.clone()])).await?).await?])).await?, ' ', "").await?;
shown_29.push_str(")");
Val::from(shown_29) }, rows.clone()])).await?;
}
if world.is_true(&copied_rooms).await? && (!contains(world, &call(world, "persistence.sqlite.gateway._hosted_rooms_legacy_import:table_columns", Args::new([legacy.clone(), text("hosted_rooms")])).await?, &text("event_bytes")).await?) {
world.call(&target, "execute", Args::new([world.call(&event_bytes_backfill, "format", Args::default().with("where", { let mut shown_30 = String::new();
shown_30.push_str("room_id IN (");
shown_30 += &shown(world, &world.call(&text(", "), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([copied_rooms.clone()])).await?).await?])).await?, ' ', "").await?;
shown_30.push_str(")");
Val::from(shown_30) })).await?, copied_rooms.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_4, done_5).await?;
        call(world, "builtins:len", Args::new([copied_rooms.clone()])).await
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_legacy_import:_copy_rows.<locals>.<lambda>`
fn copy_rows_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok(Val::tuple([
            Val::Bool(!equal(world, &name, &text("hosted_rooms")).await?),
            name.clone(),
        ]))
    })
}

/// `persistence.sqlite.gateway._hosted_rooms_legacy_import:import_legacy_rooms`
fn import_legacy_rooms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let db_path = locals.take("db_path");
        let source = call(
            world,
            "persistence.sqlite.gateway._hosted_rooms_legacy_import:source_path",
            Args::new([db_path.clone()]),
        )
        .await?;
        if source.is_none()
            || world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.gateway._hosted_rooms_legacy_import:settled",
                        Args::new([conn.clone(), db_path.clone()]),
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
                Args::new([text("SAVEPOINT legacy_import")]),
            )
            .await?;
        let mut copied = Val::None;
        let mut done_1 = block(async {
            copied = if world
                .is_true(&world.call(&source, "is_file", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "persistence.sqlite.gateway._hosted_rooms_legacy_import:_copy_rows",
                    Args::new([conn.clone(), source.clone()]),
                )
                .await?
            } else {
                Val::Int(0)
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("sqlite3:Error").await?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
world.call(&conn, "execute", Args::new([text("ROLLBACK TO legacy_import")])).await?;
world.call(&conn, "execute", Args::new([text("RELEASE legacy_import")])).await?;
world.call(&world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:_failed_sources").await?, "add", Args::new([source.clone()])).await?;
world.call(&world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:logger").await?, "warning", Args::new([text("hosted rooms: could not import the pre-isolation %s (%s); will retry on the next start"), source.clone(), exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("CREATE TABLE IF NOT EXISTS ");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:MARKER_TABLE").await?, ' ', "").await?;
shown_3.push_str(" (source TEXT PRIMARY KEY, imported_at REAL NOT NULL, rooms INTEGER NOT NULL)");
Val::from(shown_3) }])).await?;
        world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("INSERT OR IGNORE INTO ");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:MARKER_TABLE").await?, ' ', "").await?;
shown_4.push_str(" (source, imported_at, rooms) VALUES (?, ?, ?)");
Val::from(shown_4) }, Val::tuple([world.look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:SOURCE_NAME").await?, call(world, "persistence.sqlite.gateway._hosted_rooms_legacy_import:clock", Args::new([Val::None])).await?, copied.clone()])])).await?;
        world
            .call(&conn, "execute", Args::new([text("RELEASE legacy_import")]))
            .await?;
        if world.is_true(&copied).await? {
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.gateway._hosted_rooms_legacy_import:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("hosted rooms: imported %d pre-isolation Group Chat(s) from %s"),
                        copied.clone(),
                        source.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway._hosted_rooms_legacy_import:source_path",
        source_path
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_legacy_import:settled",
        settled
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_legacy_import:_select_expressions",
        select_expressions
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_legacy_import:_copy_rows",
        copy_rows
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_legacy_import:_copy_rows.<locals>.<lambda>",
        copy_rows_lambda
    ),
    code!(
        "persistence.sqlite.gateway._hosted_rooms_legacy_import:import_legacy_rooms",
        import_legacy_rooms
    ),
];
