//! `persistence.sqlite.admin.profile_repair` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.admin.profile_repair:_rekey_origin_json`
fn rekey_origin_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let origin_json = locals.take("origin_json");
        let profile = locals.take("profile");
        let payload = call(
            world,
            "persistence.sqlite.admin.profile_repair:_receipt",
            Args::new([origin_json.clone()]),
        )
        .await?;
        if payload.is_none()
            || (equal(
                world,
                &world
                    .call(&payload, "get", Args::new([text("profile")]))
                    .await?,
                &profile,
            )
            .await?)
        {
            return Ok(origin_json.clone());
        }
        put_item(world, &payload, &text("profile"), profile.clone()).await?;
        call(world, "json:dumps", Args::new([payload.clone()])).await
    })
}

/// `persistence.sqlite.admin.profile_repair:_rekey_routing_entry`
fn rekey_routing_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry_json = locals.take("entry_json");
        let new_ns = locals.take("new_ns");
        let profile = locals.take("profile");
        let payload = call(
            world,
            "persistence.sqlite.admin.profile_repair:_receipt",
            Args::new([entry_json.clone()]),
        )
        .await?;
        if payload.is_none() {
            return Ok(entry_json.clone());
        }
        let mut changed = Val::Bool(false);
        let session_key = world
            .call(&payload, "get", Args::new([text("session_key")]))
            .await?;
        if world
            .is_instance(&session_key, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &session_key,
                            "startswith",
                            Args::new([world
                                .look_up(
                                    "persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX",
                                )
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            put_item(world, &payload, &text("session_key"), op(world, Op::Add, &new_ns, &item(world, &session_key, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX").await?])).await?, Val::None, Val::None).await?).await?).await?).await?;
            changed = Val::Bool(true);
        }
        let origin = world
            .call(&payload, "get", Args::new([text("origin")]))
            .await?;
        if world
            .is_instance(&origin, &world.name("builtins:dict")?)
            .await?
            && (!equal(
                world,
                &world
                    .call(&origin, "get", Args::new([text("profile")]))
                    .await?,
                &profile,
            )
            .await?)
        {
            put_item(world, &origin, &text("profile"), profile.clone()).await?;
            changed = Val::Bool(true);
        }
        Ok(if world.is_true(&changed).await? {
            call(world, "json:dumps", Args::new([payload.clone()])).await?
        } else {
            entry_json.clone()
        })
    })
}

/// `persistence.sqlite.admin.profile_repair:_rekey_routing_rows`
fn rekey_routing_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let legacy_routes = locals.take("legacy_routes");
        let new_ns = locals.take("new_ns");
        let profile = locals.take("profile");
        let mut moved = Val::Int(0);
        let mut rowid = Val::None;
        let mut scope = Val::None;
        let mut entry_json = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:sorted", Args::new([legacy_routes.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let legacy_route = thing_2;
            if !(world
                .is_true(
                    &world
                        .call(
                            &legacy_route,
                            "startswith",
                            Args::new([world
                                .look_up(
                                    "persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX",
                                )
                                .await?]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let new_route = op(
                world,
                Op::Add,
                &new_ns,
                &item(
                    world,
                    &legacy_route,
                    &slice(
                        world,
                        call(
                            world,
                            "builtins:len",
                            Args::new([world
                                .look_up(
                                    "persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX",
                                )
                                .await?]),
                        )
                        .await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT rowid, scope, entry_json FROM gateway_routing WHERE session_key = ?"), Val::tuple([legacy_route.clone()])])).await?, "fetchall", Args::default()).await?;
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
                rowid = part_5;
                scope = part_6;
                entry_json = part_7;
                if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM gateway_routing WHERE scope = ? AND session_key = ? AND rowid <> ?"), Val::tuple([scope.clone(), new_route.clone(), rowid.clone()])])).await?, "fetchone", Args::default()).await?).await? {
world.call(&conn, "execute", Args::new([text("DELETE FROM gateway_routing WHERE rowid = ?"), Val::tuple([rowid.clone()])])).await?;
}
else {
world.call(&conn, "execute", Args::new([text("UPDATE gateway_routing SET session_key = ?, entry_json = ? WHERE rowid = ?"), Val::tuple([new_route.clone(), call(world, "persistence.sqlite.admin.profile_repair:_rekey_routing_entry", Args::new([entry_json.clone(), new_ns.clone(), profile.clone()])).await?, rowid.clone()])])).await?;
}
                moved = change(world, Op::Add, &moved, &Val::Int(1)).await?;
            }
        }
        Ok(moved.clone())
    })
}

/// `persistence.sqlite.admin.profile_repair:_rekey_meta_receipts`
fn rekey_meta_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let meta_keys = locals.take("meta_keys");
        let new_ns = locals.take("new_ns");
        let profile = locals.take("profile");
        let legacy_routes = locals.take("legacy_routes");
        let meta_rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT key, value FROM state_meta WHERE key IN (");
shown_1 += &shown(world, &call(world, "persistence.sqlite.admin.profile_repair:_session_ids_placeholders", Args::new([meta_keys.clone()])).await?, ' ', "").await?;
shown_1.push_str(")");
Val::from(shown_1) }, meta_keys.clone()])).await?, "fetchall", Args::default()).await?;
        let mut entry_key = Val::None;
        let mut origin = Val::None;
        let mut each_2 = Each::of(world, &meta_rows).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let key = part_4;
            let value = part_5;
            let receipt = call(
                world,
                "persistence.sqlite.admin.profile_repair:_receipt",
                Args::new([value.clone()]),
            )
            .await?;
            if receipt.is_none() {
                continue;
            }
            let mut mutated = Val::Bool(false);
            let route = world
                .call(&receipt, "get", Args::new([text("route")]))
                .await?;
            if world.is_instance(&route, &world.name("builtins:str")?).await? && world.is_true(&world.call(&route, "startswith", Args::new([world.look_up("persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX").await?])).await?).await? {
world.call(&legacy_routes, "add", Args::new([route.clone()])).await?;
put_item(world, &receipt, &text("route"), op(world, Op::Add, &new_ns, &item(world, &route, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX").await?])).await?, Val::None, Val::None).await?).await?).await?).await?;
mutated = Val::Bool(true);
}
            let entry = world
                .call(&receipt, "get", Args::new([text("entry")]))
                .await?;
            if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
            {
                entry_key = world
                    .call(&entry, "get", Args::new([text("session_key")]))
                    .await?;
                if world.is_instance(&entry_key, &world.name("builtins:str")?).await? && world.is_true(&world.call(&entry_key, "startswith", Args::new([world.look_up("persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX").await?])).await?).await? {
world.call(&legacy_routes, "add", Args::new([entry_key.clone()])).await?;
put_item(world, &entry, &text("session_key"), op(world, Op::Add, &new_ns, &item(world, &entry_key, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX").await?])).await?, Val::None, Val::None).await?).await?).await?).await?;
mutated = Val::Bool(true);
}
                origin = world
                    .call(&entry, "get", Args::new([text("origin")]))
                    .await?;
                if world
                    .is_instance(&origin, &world.name("builtins:dict")?)
                    .await?
                    && (!equal(
                        world,
                        &world
                            .call(&origin, "get", Args::new([text("profile")]))
                            .await?,
                        &profile,
                    )
                    .await?)
                {
                    put_item(world, &origin, &text("profile"), profile.clone()).await?;
                    mutated = Val::Bool(true);
                }
            }
            if world.is_true(&mutated).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE state_meta SET value = ? WHERE key = ?"),
                            Val::tuple([
                                call(world, "json:dumps", Args::new([receipt.clone()])).await?,
                                key.clone(),
                            ]),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin.profile_repair:_stored_profile`
fn stored_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let name = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = value.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        Ok({
            let first_2 = name.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                Val::None
            }
        })
    })
}

/// `persistence.sqlite.admin.profile_repair:_table_columns`
fn table_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("PRAGMA table_info('");
                            shown_4 += &shown(world, &table, ' ', "").await?;
                            shown_4.push_str("')");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &Val::Int(1)).await?);
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.admin.profile_repair:_ledgered_session_ids`
fn ledgered_session_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let read = world.closure(
            "persistence.sqlite.admin.profile_repair:_ledgered_session_ids.<locals>._read",
            &[],
            ledgered_session_ids_read,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[],
        );
        world
            .call(&holder, "_read_retrying_ioerr", Args::new([read.clone()]))
            .await
    })
}

/// `persistence.sqlite.admin.profile_repair:_ledgered_session_ids.<locals>._read`
fn ledgered_session_ids_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let tables = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type='table' AND name IN ('session_admissions', 'worker_executions')")])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &row, &Val::Int(0)).await?);
}
all_1 }).await?;
        let ids = call(world, "builtins:set", Args::default()).await?;
        if contains(world, &tables, &text("session_admissions")).await? {
            world
                .call(
                    &ids,
                    "update",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(
                            world,
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text(
                                        "SELECT DISTINCT target_session_id FROM session_admissions",
                                    )]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let r = thing_6;
                            all_4.push(item(world, &r, &Val::Int(0)).await?);
                        }
                        all_4
                    })]),
                )
                .await?;
        }
        if contains(world, &tables, &text("worker_executions")).await? {
            world
                .call(
                    &ids,
                    "update",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text(
                                        "SELECT DISTINCT session_id FROM worker_executions",
                                    )]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let r = thing_9;
                            all_7.push(item(world, &r, &Val::Int(0)).await?);
                        }
                        all_7
                    })]),
                )
                .await?;
        }
        Ok(ids.clone())
    })
}

/// `persistence.sqlite.admin.profile_repair:_insert_row`
fn insert_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let values = locals.take("values");
        let skip = locals.take("skip");
        let columns = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin.profile_repair:_table_columns",
                    Args::new([conn.clone(), table.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let c = thing_3;
                if !((contains(world, &values, &c).await?) && (!contains(world, &skip, &c).await?))
                {
                    continue;
                }
                all_1.push(c.clone());
            }
            all_1
        });
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("INSERT INTO ");
                        shown_4 += &shown(world, &table, ' ', "").await?;
                        shown_4.push_str(" (");
                        shown_4 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([columns.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(") VALUES (");
                        shown_4 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([list({
                                        let mut all_5 = Vec::new();
                                        let mut each_6 = Each::of(world, &columns).await?;
                                        while let Some(thing_7) = each_6.next(world).await? {
                                            let _unused = thing_7;
                                            all_5.push(text("?"));
                                        }
                                        all_5
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str(")");
                        Val::from(shown_4)
                    },
                    list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(world, &columns).await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let c = thing_10;
                            all_8.push(item(world, &values, &c).await?);
                        }
                        all_8
                    }),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin._absent`
fn sqlite_profile_repair_admin_absent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = world.get(&this, "read_only").await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&this, "db_path").await?,
                                    "exists",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.find_crossed_profile_sessions`
fn sqlite_profile_repair_admin_find_crossed_profile_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let owner = locals.take("owner");
        let found = {
            let new_1 = NewDict::default();
            new_1.put(text("mislabelled"), list(vec![]));
            new_1.put(text("foreign"), list(vec![]));
            new_1.put(text("crossed_parents"), list(vec![]));
            new_1.done()
        };
        if world
            .is_true(&world.call(&this, "_absent", Args::default()).await?)
            .await?
        {
            return Ok(found.clone());
        }
        let mut rows = Val::None;
        let mut ledgered = Val::None;
        let scope_2 = world.call(&this, "_reader", Args::default()).await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
let holder = entered_4;
rows = world.call(&holder, "_read_all", Args::new([text("SELECT s.id, s.session_key, s.profile_name, s.parent_session_id, s.message_count,        p.session_key AS parent_session_key FROM sessions s LEFT JOIN sessions p ON p.id = s.parent_session_id WHERE s.session_key LIKE 'agent:%' ORDER BY s.started_at, s.id")])).await?;
ledgered = call(world, "persistence.sqlite.admin.profile_repair:_ledgered_session_ids", Args::new([holder.clone()])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_2, done_3).await?;
        let mut each_5 = Each::of(world, &rows).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let row = thing_6;
            let key_profile = call(
                world,
                "persistence.sqlite.admin.profile_repair:session_key_profile",
                Args::new([item(world, &row, &text("session_key")).await?]),
            )
            .await?;
            if key_profile.is_none() {
                continue;
            }
            let label = call(
                world,
                "persistence.sqlite.admin.profile_repair:_stored_profile",
                Args::new([item(world, &row, &text("profile_name")).await?]),
            )
            .await?;
            if !label.is_none() && (!equal(world, &label, &key_profile).await?) {
                world
                    .call(
                        &item(world, &found, &text("mislabelled")).await?,
                        "append",
                        Args::new([{
                            let new_7 = NewDict::default();
                            new_7.put(text("id"), item(world, &row, &text("id")).await?);
                            new_7.put(
                                text("session_key"),
                                item(world, &row, &text("session_key")).await?,
                            );
                            new_7.put(text("profile_name"), label.clone());
                            new_7.put(text("key_profile"), key_profile.clone());
                            new_7.done()
                        }]),
                    )
                    .await?;
            }
            if !equal(world, &key_profile, &owner).await? {
                world
                    .call(
                        &item(world, &found, &text("foreign")).await?,
                        "append",
                        Args::new([{
                            let new_8 = NewDict::default();
                            new_8.put(text("id"), item(world, &row, &text("id")).await?);
                            new_8.put(
                                text("session_key"),
                                item(world, &row, &text("session_key")).await?,
                            );
                            new_8.put(text("key_profile"), key_profile.clone());
                            new_8.put(
                                text("message_count"),
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([{
                                        let first_9 =
                                            item(world, &row, &text("message_count")).await?;
                                        if world.is_true(&first_9).await? {
                                            first_9
                                        } else {
                                            Val::Int(0)
                                        }
                                    }]),
                                )
                                .await?,
                            );
                            new_8.put(
                                text("parent_session_id"),
                                item(world, &row, &text("parent_session_id")).await?,
                            );
                            new_8.put(
                                text("ledgered"),
                                Val::Bool(
                                    contains(
                                        world,
                                        &ledgered,
                                        &item(world, &row, &text("id")).await?,
                                    )
                                    .await?,
                                ),
                            );
                            new_8.done()
                        }]),
                    )
                    .await?;
            }
            let parent_profile = call(
                world,
                "persistence.sqlite.admin.profile_repair:session_key_profile",
                Args::new([item(world, &row, &text("parent_session_key")).await?]),
            )
            .await?;
            if !parent_profile.is_none() && (!equal(world, &parent_profile, &key_profile).await?) {
                world
                    .call(
                        &item(world, &found, &text("crossed_parents")).await?,
                        "append",
                        Args::new([{
                            let new_10 = NewDict::default();
                            new_10.put(text("id"), item(world, &row, &text("id")).await?);
                            new_10.put(text("key_profile"), key_profile.clone());
                            new_10.put(
                                text("parent_session_id"),
                                item(world, &row, &text("parent_session_id")).await?,
                            );
                            new_10.put(text("parent_profile"), parent_profile.clone());
                            new_10.done()
                        }]),
                    )
                    .await?;
            }
        }
        Ok(found.clone())
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.list_gateway_routing_rows`
fn sqlite_profile_repair_admin_list_gateway_routing_rows(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.call(&this, "_absent", Args::default()).await?)
            .await?
        {
            return Ok(list(vec![]));
        }
        let scope_1 = world.call(&this, "_reader", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = entered_3;
return Ok(Flow::Return(list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&holder, "_read_all", Args::new([text("SELECT scope, session_key, entry_json, updated_at FROM gateway_routing ORDER BY scope, session_key")])).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
all_4.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
}
all_4 })));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.gateway_routing_row`
fn sqlite_profile_repair_admin_gateway_routing_row(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope = locals.take("scope");
        let keys = locals.take("keys");
        if world
            .is_true(&world.call(&this, "_absent", Args::default()).await?)
            .await?
        {
            return Ok(Val::None);
        }
        let scope_1 = world.call(&this, "_reader", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = entered_3;
let mut each_4 = Each::of(world, &keys).await?;
while let Some(thing_5) = each_4.next(world).await? {
let key = thing_5;
let rows = world.call(&holder, "_read_all", Args::new([text("SELECT scope, session_key, entry_json, updated_at FROM gateway_routing WHERE scope = ? AND session_key = ?"), Val::tuple([scope.clone(), key.clone()])])).await?;
if world.is_true(&rows).await? {
return Ok(Flow::Return(call(world, "builtins:dict", Args::new([item(world, &rows, &Val::Int(0)).await?])).await?));
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.find_profile_less_telegram_topic_rows`
fn sqlite_profile_repair_admin_find_profile_less_telegram_topic_rows(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.call(&this, "_absent", Args::default()).await?)
            .await?
        {
            return Ok(list(vec![]));
        }
        let read = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.find_profile_less_telegram_topic_rows.<locals>._read", &[], sqlite_profile_repair_admin_find_profile_less_telegram_topic_rows_read, vec![Param { name: "conn", kind: "", default: None }], &[]);
        let out = list(vec![]);
        let mut rows = Val::None;
        let scope_1 = world.call(&this, "_reader", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            rows = world
                .call(&holder, "_read_retrying_ioerr", Args::new([read.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            let key_profile = call(
                world,
                "persistence.sqlite.admin.profile_repair:session_key_profile",
                Args::new([item(world, &row, &text("session_key")).await?]),
            )
            .await?;
            if !contains(
                world,
                &Val::tuple([Val::None, text("default")]),
                &key_profile,
            )
            .await?
            {
                world
                    .call(
                        &out,
                        "append",
                        Args::new([{
                            let new_6 = NewDict::default();
                            new_6.all(&row, world).await?;
                            new_6.put(text("key_profile"), key_profile.clone());
                            new_6.done()
                        }]),
                    )
                    .await?;
            }
        }
        Ok(out.clone())
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.find_profile_less_telegram_topic_rows.<locals>._read`
fn sqlite_profile_repair_admin_find_profile_less_telegram_topic_rows_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let existing = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT name FROM sqlite_master WHERE type='table' AND name = 'telegram_dm_topic_bindings'")])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &row, &Val::Int(0)).await?);
}
all_1 }).await?;
        if !world.is_true(&existing).await?
            || (!contains(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin.profile_repair:_table_columns",
                    Args::new([conn.clone(), text("telegram_dm_topic_bindings")]),
                )
                .await?,
                &text("profile_name"),
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT chat_id, thread_id, session_key FROM telegram_dm_topic_bindings WHERE profile_name = 'default' ORDER BY chat_id, thread_id")])).await?).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                all_4.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
            }
            all_4
        }))
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.count_messages_all`
fn sqlite_profile_repair_admin_count_messages_all(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        if world
            .is_true(&world.call(&this, "_absent", Args::default()).await?)
            .await?
        {
            return Ok(Val::Int(0));
        }
        let mut row = Val::None;
        let scope_1 = world.call(&this, "_reader", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            row = world
                .call(
                    &holder,
                    "_read_one",
                    Args::new([
                        text("SELECT COUNT(*) FROM messages WHERE session_id = ?"),
                        Val::tuple([session_id.clone()]),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_sessions_to_key_profile`
fn sqlite_profile_repair_admin_relabel_sessions_to_key_profile(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ids = locals.take("ids");
        let wanted = Shared::of(call(world, "builtins:list", Args::new([ids.clone()])).await?);
        if !world.is_true(&wanted.get()).await? {
            return Ok(Val::Int(0));
        }
        let do_ = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_sessions_to_key_profile.<locals>._do", &[], sqlite_profile_repair_admin_relabel_sessions_to_key_profile_do, vec![Param { name: "conn", kind: "", default: None }], &[("wanted", &wanted)]);
        let scope_1 = world
            .call(
                &this,
                "_writer",
                Args::new([text("relabel_sessions_to_key_profile")]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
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

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_sessions_to_key_profile.<locals>._do`
fn sqlite_profile_repair_admin_relabel_sessions_to_key_profile_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let wanted = locals.shared("wanted");
        let mut changed = Val::Int(0);
        let mut session_id = Val::None;
        let mut session_key = Val::None;
        let mut target = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.admin.profile_repair:_id_chunks",
                Args::new([wanted.get()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let chunk = thing_2;
            let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT id, session_key FROM sessions WHERE id IN (");
shown_3 += &shown(world, &call(world, "persistence.sqlite.admin.profile_repair:_session_ids_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_3.push_str(")");
Val::from(shown_3) }, chunk.clone()])).await?, "fetchall", Args::default()).await?;
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                session_id = part_6;
                session_key = part_7;
                target = call(
                    world,
                    "persistence.sqlite.admin.profile_repair:session_key_profile",
                    Args::new([session_key.clone()]),
                )
                .await?;
                if target.is_none() {
                    continue;
                }
                changed = change(world, Op::Add, &changed, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET profile_name = ? WHERE id = ? AND profile_name IS NOT ?"), Val::tuple([target.clone(), session_id.clone(), target.clone()])])).await?, "rowcount").await?).await?;
            }
        }
        Ok(changed.clone())
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.sever_crossed_parents`
fn sqlite_profile_repair_admin_sever_crossed_parents(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ids = locals.take("ids");
        let wanted = Shared::of(call(world, "builtins:list", Args::new([ids.clone()])).await?);
        if !world.is_true(&wanted.get()).await? {
            return Ok(Val::Int(0));
        }
        let do_ = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.sever_crossed_parents.<locals>._do", &[], sqlite_profile_repair_admin_sever_crossed_parents_do, vec![Param { name: "conn", kind: "", default: None }], &[("wanted", &wanted)]);
        let scope_1 = world
            .call(&this, "_writer", Args::new([text("sever_crossed_parents")]))
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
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

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.sever_crossed_parents.<locals>._do`
fn sqlite_profile_repair_admin_sever_crossed_parents_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let wanted = locals.shared("wanted");
        let mut severed = Val::Int(0);
        let mut session_id = Val::None;
        let mut key = Val::None;
        let mut parent_key = Val::None;
        let mut mine = Val::None;
        let mut theirs = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.admin.profile_repair:_id_chunks",
                Args::new([wanted.get()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let chunk = thing_2;
            let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT s.id, s.session_key, p.session_key FROM sessions s JOIN sessions p ON p.id = s.parent_session_id WHERE s.id IN (");
shown_3 += &shown(world, &call(world, "persistence.sqlite.admin.profile_repair:_session_ids_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_3.push_str(")");
Val::from(shown_3) }, chunk.clone()])).await?, "fetchall", Args::default()).await?;
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
                session_id = part_6;
                key = part_7;
                parent_key = part_8;
                let [part_9, part_10] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "persistence.sqlite.admin.profile_repair:session_key_profile",
                            Args::new([key.clone()]),
                        )
                        .await?,
                        call(
                            world,
                            "persistence.sqlite.admin.profile_repair:session_key_profile",
                            Args::new([parent_key.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                mine = part_9;
                theirs = part_10;
                if !mine.is_none() && !theirs.is_none() && (!equal(world, &mine, &theirs).await?) {
                    severed = change(world, Op::Add, &severed, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET parent_session_id = NULL WHERE id = ?"), Val::tuple([session_id.clone()])])).await?, "rowcount").await?).await?;
                }
            }
        }
        Ok(severed.clone())
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.export_session_for_move`
fn sqlite_profile_repair_admin_export_session_for_move(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        if world
            .is_true(&world.call(&this, "_absent", Args::default()).await?)
            .await?
        {
            return Ok(Val::None);
        }
        let read = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.export_session_for_move.<locals>._read", &[], sqlite_profile_repair_admin_export_session_for_move_read, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id)]);
        let mut payload = Val::None;
        let mut ledgered = Val::None;
        let scope_1 = world.call(&this, "_reader", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            payload = world
                .call(&holder, "_read_retrying_ioerr", Args::new([read.clone()]))
                .await?;
            ledgered = Val::Bool(
                !payload.is_none()
                    && (contains(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.admin.profile_repair:_ledgered_session_ids",
                            Args::new([holder.clone()]),
                        )
                        .await?,
                        &session_id.get(),
                    )
                    .await?),
            );
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if world.is_true(&ledgered).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin.profile_repair:SessionLedgered",
                    Args::new([call(
                        world,
                        "persistence.sqlite.admin.profile_repair:SessionId",
                        Args::new([session_id.get()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        Ok(payload.clone())
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.export_session_for_move.<locals>._read`
fn sqlite_profile_repair_admin_export_session_for_move_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let session_id = locals.shared("session_id");
        let session = world
            .call(
                &world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([
                            text("SELECT * FROM sessions WHERE id = ?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if session.is_none() {
            return Ok(Val::None);
        }
        let stored = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.export_session_for_move.<locals>._read.<locals>._stored", &[], sqlite_profile_repair_admin_export_session_for_move_read_stored, vec![Param { name: "prompt_hash", kind: "", default: None }], &[("conn", &conn)]);
        let prompt = if world
            .is_true(&item(world, &session, &text("system_prompt_hash")).await?)
            .await?
        {
            world
                .call(
                    &stored,
                    "__call__",
                    Args::new([item(world, &session, &text("system_prompt_hash")).await?]),
                )
                .await?
        } else {
            Val::None
        };
        let tool_pin = if world
            .is_true(&item(world, &session, &text("tool_names")).await?)
            .await?
        {
            world
                .call(
                    &stored,
                    "__call__",
                    Args::new([item(world, &session, &text("tool_names")).await?]),
                )
                .await?
        } else {
            Val::None
        };
        let messages = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([
                            text("SELECT * FROM messages WHERE session_id = ? ORDER BY id"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
            }
            all_1
        });
        let usage = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([
                            text("SELECT * FROM session_model_usage WHERE session_id = ?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let r = thing_6;
                all_4.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
            }
            all_4
        });
        Ok({
            let new_7 = NewDict::default();
            new_7.put(
                text("session"),
                call(world, "builtins:dict", Args::new([session.clone()])).await?,
            );
            new_7.put(text("system_prompt"), prompt.clone());
            new_7.put(text("tool_pin"), tool_pin.clone());
            new_7.put(text("messages"), messages.clone());
            new_7.put(text("usage"), usage.clone());
            new_7.done()
        })
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.export_session_for_move.<locals>._read.<locals>._stored`
fn sqlite_profile_repair_admin_export_session_for_move_read_stored(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prompt_hash = locals.take("prompt_hash");
        let conn = locals.shared("conn");
        let row = world
            .call(
                &world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([
                            text("SELECT prompt FROM system_prompts WHERE hash = ?"),
                            Val::tuple([prompt_hash.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.import_moved_session`
fn sqlite_profile_repair_admin_import_moved_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let payload = locals.shared("payload");
        let profile_name = locals.shared("profile_name");
        let session = Shared::of(
            call(
                world,
                "builtins:dict",
                Args::new([item(world, &payload.get(), &text("session")).await?]),
            )
            .await?,
        );
        let session_id = Shared::of(item(world, &session.get(), &text("id")).await?);
        let do_ = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.import_moved_session.<locals>._do", &[], sqlite_profile_repair_admin_import_moved_session_do, vec![Param { name: "conn", kind: "", default: None }], &[("payload", &payload), ("profile_name", &profile_name), ("session", &session), ("session_id", &session_id)]);
        let scope_1 = world
            .call(&this, "_writer", Args::new([text("import_moved_session")]))
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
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

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.import_moved_session.<locals>._do`
fn sqlite_profile_repair_admin_import_moved_session_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let payload = locals.shared("payload");
        let profile_name = locals.shared("profile_name");
        let session = locals.shared("session");
        let session_id = locals.shared("session_id");
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT 1 FROM sessions WHERE id = ?"),
                                    Val::tuple([session_id.get()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(text("present"));
        }
        let new_1 = profile_name.get();
        put_item(world, &session.get(), &text("profile_name"), new_1).await?;
        let parent_id = world
            .call(
                &session.get(),
                "get",
                Args::new([text("parent_session_id")]),
            )
            .await?;
        if world.is_true(&parent_id).await?
            && (world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT 1 FROM sessions WHERE id = ?"),
                                Val::tuple([parent_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none())
        {
            let new_2 = Val::None;
            put_item(world, &session.get(), &text("parent_session_id"), new_2).await?;
        }
        let title = world
            .call(&session.get(), "get", Args::new([text("title")]))
            .await?;
        if !title.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM sessions WHERE title = ?"),
                                        Val::tuple([title.clone()]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            let suffix = {
                let mut shown_3 = String::new();
                shown_3.push_str(" (");
                shown_3 += &shown(
                    world,
                    &item(
                        world,
                        &session_id.get(),
                        &slice(world, Val::Int(-12), Val::None, Val::None).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str(")");
                Val::from(shown_3)
            };
            let new_4 = op(
                world,
                Op::Add,
                &item(
                    world,
                    &title,
                    &slice(
                        world,
                        Val::None,
                        op(
                            world,
                            Op::Sub,
                            &world
                                .look_up("persistence.sqlite.admin.profile_repair:MAX_TITLE_LENGTH")
                                .await?,
                            &call(world, "builtins:len", Args::new([suffix.clone()])).await?,
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                &suffix,
            )
            .await?;
            put_item(world, &session.get(), &text("title"), new_4).await?;
        }
        let new_5 = world
            .call(
                &world
                    .look_up("persistence.sqlite.admin.profile_repair:StoreHolder")
                    .await?,
                "_store_system_prompt",
                Args::new([
                    conn.clone(),
                    world
                        .call(&payload.get(), "get", Args::new([text("system_prompt")]))
                        .await?,
                ]),
            )
            .await?;
        put_item(world, &session.get(), &text("system_prompt_hash"), new_5).await?;
        if (!world
            .call(&payload.get(), "get", Args::new([text("tool_pin")]))
            .await?
            .is_none())
            || (equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([{
                        let first_7 = world
                            .call(&session.get(), "get", Args::new([text("tool_names")]))
                            .await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                &Val::Int(64),
            )
            .await?)
        {
            let new_6 = world
                .call(
                    &world
                        .look_up("persistence.sqlite.admin.profile_repair:StoreHolder")
                        .await?,
                    "_store_system_prompt",
                    Args::new([
                        conn.clone(),
                        world
                            .call(&payload.get(), "get", Args::new([text("tool_pin")]))
                            .await?,
                    ]),
                )
                .await?;
            put_item(world, &session.get(), &text("tool_names"), new_6).await?;
        }
        call(
            world,
            "persistence.sqlite.admin.profile_repair:_insert_row",
            Args::new([conn.clone(), text("sessions"), session.get()]).with(
                "skip",
                call(world, "builtins:frozenset", Args::default()).await?,
            ),
        )
        .await?;
        let mut each_8 = Each::of(world, &{
            let first_10 = world
                .call(&payload.get(), "get", Args::new([text("messages")]))
                .await?;
            if world.is_true(&first_10).await? {
                first_10
            } else {
                list(vec![])
            }
        })
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let message = thing_9;
            call(
                world,
                "persistence.sqlite.admin.profile_repair:_insert_row",
                Args::new([conn.clone(), text("messages"), {
                    let new_11 = NewDict::default();
                    new_11.all(&message, world).await?;
                    new_11.put(text("session_id"), session_id.get());
                    new_11.done()
                }])
                .with(
                    "skip",
                    world
                        .look_up("persistence.sqlite.admin.profile_repair:_MESSAGE_MOVE_SKIP")
                        .await?,
                ),
            )
            .await?;
        }
        let mut each_12 = Each::of(world, &{
            let first_14 = world
                .call(&payload.get(), "get", Args::new([text("usage")]))
                .await?;
            if world.is_true(&first_14).await? {
                first_14
            } else {
                list(vec![])
            }
        })
        .await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let usage = thing_13;
            call(
                world,
                "persistence.sqlite.admin.profile_repair:_insert_row",
                Args::new([conn.clone(), text("session_model_usage"), {
                    let new_15 = NewDict::default();
                    new_15.all(&usage, world).await?;
                    new_15.put(text("session_id"), session_id.get());
                    new_15.done()
                }])
                .with(
                    "skip",
                    call(world, "builtins:frozenset", Args::default()).await?,
                ),
            )
            .await?;
        }
        Ok(text("imported"))
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_moved_session`
fn sqlite_profile_repair_admin_delete_moved_session(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let do_ = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_moved_session.<locals>._do", &[], sqlite_profile_repair_admin_delete_moved_session_do, vec![Param { name: "conn", kind: "", default: None }], &[("session_id", &session_id)]);
        let mut deleted = Val::None;
        let scope_1 = world
            .call(&this, "_writer", Args::new([text("delete_moved_session")]))
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            deleted = world
                .call(&holder, "_execute_write", Args::new([do_.clone()]))
                .await?;
            if world.is_true(&deleted).await? {
                call(
                    world,
                    "persistence.sqlite.admin.profile_repair:emit_session_deleted",
                    Args::new([
                        world.get(&this, "db_path.parent").await?,
                        list(vec![session_id.get()]),
                    ])
                    .with("reason", text("profile_repair")),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        call(world, "builtins:bool", Args::new([deleted.clone()])).await
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_moved_session.<locals>._do`
fn sqlite_profile_repair_admin_delete_moved_session_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.shared("session_id");
        if world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM sessions WHERE id = ?"),
                            Val::tuple([session_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text(
                        "UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id = ?",
                    ),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM messages WHERE session_id = ?"),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM session_model_usage WHERE session_id = ?"),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM sessions WHERE id = ?"),
                    Val::tuple([session_id.get()]),
                ]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.admin.profile_repair:_delete_unreferenced_system_prompts",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.rekey_legacy_main_sessions`
fn sqlite_profile_repair_admin_rekey_legacy_main_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ids = locals.take("ids");
        let profile = locals.shared("profile");
        let wanted = Shared::of(call(world, "builtins:list", Args::new([ids.clone()])).await?);
        if !world.is_true(&wanted.get()).await? {
            return Ok(Val::Int(0));
        }
        let new_ns = Shared::of(
            op(
                world,
                Op::Add,
                &call(
                    world,
                    "persistence.sqlite.admin.profile_repair:_session_key_namespace",
                    Args::new([profile.get()]),
                )
                .await?,
                &text(":"),
            )
            .await?,
        );
        let do_ = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.rekey_legacy_main_sessions.<locals>._do", &[], sqlite_profile_repair_admin_rekey_legacy_main_sessions_do, vec![Param { name: "conn", kind: "", default: None }], &[("new_ns", &new_ns), ("profile", &profile), ("wanted", &wanted)]);
        let scope_1 = world
            .call(
                &this,
                "_writer",
                Args::new([text("rekey_legacy_main_sessions")]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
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

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.rekey_legacy_main_sessions.<locals>._do`
fn sqlite_profile_repair_admin_rekey_legacy_main_sessions_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let new_ns = locals.shared("new_ns");
        let profile = locals.shared("profile");
        let wanted = locals.shared("wanted");
        let mut changed = Val::Int(0);
        let legacy_routes = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &wanted.get()).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let sid = thing_3;
                all_1.push({
                    let mut shown_4 = String::new();
                    shown_4 += &shown(
                        world,
                        &world
                            .look_up("persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_4.push_str("local:dm:");
                    shown_4 += &shown(world, &sid, ' ', "").await?;
                    Val::from(shown_4)
                });
            }
            all_1
        })
        .await?;
        let mut session_id = Val::None;
        let mut session_key = Val::None;
        let mut origin_json = Val::None;
        let mut fixed = Val::None;
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.admin.profile_repair:_id_chunks",
                Args::new([wanted.get()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let chunk = thing_6;
            let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SELECT id, session_key, origin_json FROM sessions WHERE id IN (");
shown_7 += &shown(world, &call(world, "persistence.sqlite.admin.profile_repair:_session_ids_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_7.push_str(") AND substr(session_key, 1, 11) = 'agent:main:'");
Val::from(shown_7) }, chunk.clone()])).await?, "fetchall", Args::default()).await?;
            let mut each_8 = Each::of(world, &rows).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11, part_12] = unpack(world, &thing_9).await?;
                session_id = part_10;
                session_key = part_11;
                origin_json = part_12;
                world
                    .call(&legacy_routes, "add", Args::new([session_key.clone()]))
                    .await?;
                changed = change(world, Op::Add, &changed, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE sessions SET session_key = ?, profile_name = ?, origin_json = ? WHERE id = ? AND session_key = ?"), Val::tuple([op(world, Op::Add, &new_ns.get(), &item(world, &session_key, &slice(world, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX").await?])).await?, Val::None, Val::None).await?).await?).await?, profile.get(), call(world, "persistence.sqlite.admin.profile_repair:_rekey_origin_json", Args::new([origin_json.clone(), profile.get()])).await?, session_id.clone(), session_key.clone()])])).await?, "rowcount").await?).await?;
            }
            let mut each_13 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_17 = String::new();
shown_17.push_str("SELECT id, origin_json FROM sessions WHERE id IN (");
shown_17 += &shown(world, &call(world, "persistence.sqlite.admin.profile_repair:_session_ids_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_17.push_str(") AND substr(session_key, 1, ?) = ?");
Val::from(shown_17) }, Val::tuple({ let mut all_18 = Vec::new();
all_18.extend(world.items(&chunk).await?);
all_18.push(call(world, "builtins:len", Args::new([new_ns.get()])).await?);
all_18.push(new_ns.get());
all_18 })])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let [part_15, part_16] = unpack(world, &thing_14).await?;
                session_id = part_15;
                origin_json = part_16;
                if !equal(
                    world,
                    &{
                        fixed = call(
                            world,
                            "persistence.sqlite.admin.profile_repair:_rekey_origin_json",
                            Args::new([origin_json.clone(), profile.get()]),
                        )
                        .await?;
                        fixed.clone()
                    },
                    &origin_json,
                )
                .await?
                {
                    world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("UPDATE sessions SET origin_json = ? WHERE id = ?"),
                                Val::tuple([fixed.clone(), session_id.clone()]),
                            ]),
                        )
                        .await?;
                }
            }
            let meta_keys = list({
                let mut all_19 = Vec::new();
                let mut each_20 = Each::of(world, &chunk).await?;
                while let Some(thing_21) = each_20.next(world).await? {
                    let sid = thing_21;
                    let mut each_22 = Each::of(
                        world,
                        &Val::tuple([
                            world
                                .look_up("persistence.sqlite.admin.profile_repair:POLICY_PREFIX")
                                .await?,
                            world
                                .look_up(
                                    "persistence.sqlite.admin.profile_repair:API_BINDING_PREFIX",
                                )
                                .await?,
                        ]),
                    )
                    .await?;
                    while let Some(thing_23) = each_22.next(world).await? {
                        let prefix = thing_23;
                        all_19.push(op(world, Op::Add, &prefix, &sid).await?);
                    }
                }
                all_19
            });
            call(
                world,
                "persistence.sqlite.admin.profile_repair:_rekey_meta_receipts",
                Args::new([
                    conn.clone(),
                    meta_keys.clone(),
                    new_ns.get(),
                    profile.get(),
                    legacy_routes.clone(),
                ]),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.admin.profile_repair:_rekey_routing_rows",
            Args::new([
                conn.clone(),
                legacy_routes.clone(),
                new_ns.get(),
                profile.get(),
            ]),
        )
        .await?;
        Ok(changed.clone())
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_gateway_routing_rows`
fn sqlite_profile_repair_admin_delete_gateway_routing_rows(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let rows = locals.take("rows");
        let wanted = Shared::of(call(world, "builtins:list", Args::new([rows.clone()])).await?);
        if !world.is_true(&wanted.get()).await? {
            return Ok(Val::Int(0));
        }
        let do_ = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_gateway_routing_rows.<locals>._do", &[], sqlite_profile_repair_admin_delete_gateway_routing_rows_do, vec![Param { name: "conn", kind: "", default: None }], &[("wanted", &wanted)]);
        let scope_1 = world
            .call(
                &this,
                "_writer",
                Args::new([text("delete_gateway_routing_rows")]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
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

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_gateway_routing_rows.<locals>._do`
fn sqlite_profile_repair_admin_delete_gateway_routing_rows_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let wanted = locals.shared("wanted");
        call(world, "builtins:sum", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &wanted.get()).await?;
while let Some(thing_3) = each_2.next(world).await? {
let [part_4, part_5] = unpack(world, &thing_3).await?;
let scope = part_4;
let key = part_5;
all_1.push(world.get(&world.call(&conn, "execute", Args::new([text("DELETE FROM gateway_routing WHERE scope = ? AND session_key = ?"), Val::tuple([scope.clone(), key.clone()])])).await?, "rowcount").await?);
}
all_1 })])).await
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.insert_gateway_routing_rows_if_absent`
fn sqlite_profile_repair_admin_insert_gateway_routing_rows_if_absent(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let rows = locals.take("rows");
        let wanted = Shared::of(call(world, "builtins:list", Args::new([rows.clone()])).await?);
        if !world.is_true(&wanted.get()).await? {
            return Ok(Val::Int(0));
        }
        let do_ = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.insert_gateway_routing_rows_if_absent.<locals>._do", &[], sqlite_profile_repair_admin_insert_gateway_routing_rows_if_absent_do, vec![Param { name: "conn", kind: "", default: None }], &[("wanted", &wanted)]);
        let scope_1 = world
            .call(
                &this,
                "_writer",
                Args::new([text("insert_gateway_routing_rows_if_absent")]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = entered_3;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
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

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.insert_gateway_routing_rows_if_absent.<locals>._do`
fn sqlite_profile_repair_admin_insert_gateway_routing_rows_if_absent_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let wanted = locals.shared("wanted");
        call(world, "builtins:sum", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &wanted.get()).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(world.get(&world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO gateway_routing (scope, session_key, entry_json, updated_at) VALUES (?, ?, ?, ?)"), row.clone()])).await?, "rowcount").await?);
}
all_1 })])).await
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_telegram_topic_rows`
fn sqlite_profile_repair_admin_relabel_telegram_topic_rows(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let rows = locals.take("rows");
        let wanted = Shared::of(call(world, "builtins:list", Args::new([rows.clone()])).await?);
        let counts = Shared::of({
            let new_1 = NewDict::default();
            new_1.put(text("bindings_relabelled"), Val::Int(0));
            new_1.put(text("bindings_duplicates_removed"), Val::Int(0));
            new_1.put(text("mode_rows_relabelled"), Val::Int(0));
            new_1.done()
        });
        if !world.is_true(&wanted.get()).await? {
            return Ok(counts.get());
        }
        let do_ = world.closure("persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_telegram_topic_rows.<locals>._do", &[], sqlite_profile_repair_admin_relabel_telegram_topic_rows_do, vec![Param { name: "conn", kind: "", default: None }], &[("counts", &counts), ("wanted", &wanted)]);
        let scope_2 = world
            .call(
                &this,
                "_writer",
                Args::new([text("relabel_telegram_topic_rows")]),
            )
            .await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
            let holder = entered_4;
            return Ok(Flow::Return(
                world
                    .call(&holder, "_execute_write", Args::new([do_.clone()]))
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

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_telegram_topic_rows.<locals>._do`
fn sqlite_profile_repair_admin_relabel_telegram_topic_rows_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let counts = locals.shared("counts");
        let wanted = locals.shared("wanted");
        let mode_has_profile = Val::Bool(
            contains(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin.profile_repair:_table_columns",
                    Args::new([conn.clone(), text("telegram_dm_topic_mode")]),
                )
                .await?,
                &text("profile_name"),
            )
            .await?,
        );
        let mut each_1 = Each::of(world, &wanted.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let target = call(
                world,
                "persistence.sqlite.admin.profile_repair:session_key_profile",
                Args::new([item(world, &row, &text("session_key")).await?]),
            )
            .await?;
            if contains(world, &Val::tuple([Val::None, text("default")]), &target).await? {
                continue;
            }
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    item(world, &row, &text("chat_id")).await?,
                    item(world, &row, &text("thread_id")).await?,
                ]),
            )
            .await?;
            let chat_id = part_3;
            let thread_id = part_4;
            let collides = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM telegram_dm_topic_bindings WHERE profile_name = ? AND chat_id = ? AND thread_id = ?"), Val::tuple([target.clone(), chat_id.clone(), thread_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if world.is_true(&collides).await? {
                let own_5 = counts.get();
                let index_6 = text("bindings_duplicates_removed");
                let new = change(world, Op::Add, &item(world, &own_5, &index_6).await?, &world.get(&world.call(&conn, "execute", Args::new([text("DELETE FROM telegram_dm_topic_bindings WHERE profile_name = 'default' AND chat_id = ? AND thread_id = ?"), Val::tuple([chat_id.clone(), thread_id.clone()])])).await?, "rowcount").await?).await?;
                put_item(world, &own_5, &index_6, new).await?;
            } else {
                let own_7 = counts.get();
                let index_8 = text("bindings_relabelled");
                let new = change(world, Op::Add, &item(world, &own_7, &index_8).await?, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE telegram_dm_topic_bindings SET profile_name = ? WHERE profile_name = 'default' AND chat_id = ? AND thread_id = ?"), Val::tuple([target.clone(), chat_id.clone(), thread_id.clone()])])).await?, "rowcount").await?).await?;
                put_item(world, &own_7, &index_8, new).await?;
            }
            if world.is_true(&mode_has_profile).await? && (world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM telegram_dm_topic_mode WHERE profile_name = ? AND chat_id = ?"), Val::tuple([target.clone(), chat_id.clone()])])).await?, "fetchone", Args::default()).await?.is_none()) {
let own_9 = counts.get();
let index_10 = text("mode_rows_relabelled");
let new = change(world, Op::Add, &item(world, &own_9, &index_10).await?, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE telegram_dm_topic_mode SET profile_name = ? WHERE profile_name = 'default' AND chat_id = ?"), Val::tuple([target.clone(), chat_id.clone()])])).await?, "rowcount").await?).await?;
put_item(world, &own_9, &index_10, new).await?;
}
        }
        Ok(counts.get())
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.stale_legacy_receipt_ids`
fn sqlite_profile_repair_admin_stale_legacy_receipt_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        if world
            .is_true(&world.call(&this, "_absent", Args::default()).await?)
            .await?
        {
            return Ok(list(vec![]));
        }
        let namespace = op(
            world,
            Op::Add,
            &call(
                world,
                "persistence.sqlite.admin.profile_repair:_session_key_namespace",
                Args::new([profile.clone()]),
            )
            .await?,
            &text(":"),
        )
        .await?;
        let mut rows = Val::None;
        let scope_1 = world.call(&this, "_reader", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = entered_3;
rows = world.call(&holder, "_read_all", Args::new([text("SELECT s.id AS id, m.value AS value FROM state_meta m JOIN sessions s ON m.key IN (? || s.id, ? || s.id) WHERE substr(s.session_key, 1, ?) = ?"), Val::tuple([world.look_up("persistence.sqlite.admin.profile_repair:POLICY_PREFIX").await?, world.look_up("persistence.sqlite.admin.profile_repair:API_BINDING_PREFIX").await?, call(world, "builtins:len", Args::new([namespace.clone()])).await?, namespace.clone()])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        call(world, "builtins:sorted", Args::new([set(world, { let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &rows).await?;
while let Some(thing_6) = each_5.next(world).await? {
let r = thing_6;
if !(world.is_true(&world.call(&call(world, "builtins:str", Args::new([{ let first_7 = world.call(&{ let first_8 = call(world, "persistence.sqlite.admin.profile_repair:_receipt", Args::new([item(world, &r, &text("value")).await?])).await?;
if world.is_true(&first_8).await? { first_8 } else { NewDict::default().done() } }, "get", Args::new([text("route")])).await?;
if world.is_true(&first_7).await? { first_7 } else { text("") } }])).await?, "startswith", Args::new([world.look_up("persistence.sqlite.admin.profile_repair:_LEGACY_MAIN_PREFIX").await?])).await?).await?) { continue; }
all_4.push(item(world, &r, &text("id")).await?);
}
all_4 }).await?])).await
    })
}

/// `persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.key_profiles_for_chat`
fn sqlite_profile_repair_admin_key_profiles_for_chat(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        if world
            .is_true(&world.call(&this, "_absent", Args::default()).await?)
            .await?
        {
            return call(world, "builtins:set", Args::default()).await;
        }
        let mut rows = Val::None;
        let scope_1 = world.call(&this, "_reader", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = entered_3;
rows = world.call(&holder, "_read_all", Args::new([text("SELECT DISTINCT session_key FROM sessions WHERE source = ? AND chat_id = ? AND session_key LIKE 'agent:%'"), Val::tuple([platform.clone(), call(world, "builtins:str", Args::new([chat_id.clone()])).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        set(world, {
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &rows).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let r = thing_9;
                            all_7.push(
                                call(
                                    world,
                                    "persistence.sqlite.admin.profile_repair:session_key_profile",
                                    Args::new([item(world, &r, &text("session_key")).await?]),
                                )
                                .await?,
                            );
                        }
                        all_7
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let p = thing_6;
                if !!p.is_none() {
                    continue;
                }
                all_4.push(p.clone());
            }
            all_4
        })
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.admin.profile_repair:_rekey_origin_json",
        rekey_origin_json
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:_rekey_routing_entry",
        rekey_routing_entry
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:_rekey_routing_rows",
        rekey_routing_rows
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:_rekey_meta_receipts",
        rekey_meta_receipts
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:_stored_profile",
        stored_profile
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:_table_columns",
        table_columns
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:_ledgered_session_ids",
        ledgered_session_ids
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:_ledgered_session_ids.<locals>._read",
        ledgered_session_ids_read
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:_insert_row",
        insert_row
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin._absent",
        sqlite_profile_repair_admin_absent
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.find_crossed_profile_sessions",
        sqlite_profile_repair_admin_find_crossed_profile_sessions
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.list_gateway_routing_rows",
        sqlite_profile_repair_admin_list_gateway_routing_rows
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.gateway_routing_row",
        sqlite_profile_repair_admin_gateway_routing_row
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.find_profile_less_telegram_topic_rows",
        sqlite_profile_repair_admin_find_profile_less_telegram_topic_rows
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.find_profile_less_telegram_topic_rows.<locals>._read",
        sqlite_profile_repair_admin_find_profile_less_telegram_topic_rows_read
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.count_messages_all",
        sqlite_profile_repair_admin_count_messages_all
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_sessions_to_key_profile",
        sqlite_profile_repair_admin_relabel_sessions_to_key_profile
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_sessions_to_key_profile.<locals>._do",
        sqlite_profile_repair_admin_relabel_sessions_to_key_profile_do
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.sever_crossed_parents",
        sqlite_profile_repair_admin_sever_crossed_parents
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.sever_crossed_parents.<locals>._do",
        sqlite_profile_repair_admin_sever_crossed_parents_do
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.export_session_for_move",
        sqlite_profile_repair_admin_export_session_for_move
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.export_session_for_move.<locals>._read",
        sqlite_profile_repair_admin_export_session_for_move_read
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.export_session_for_move.<locals>._read.<locals>._stored",
        sqlite_profile_repair_admin_export_session_for_move_read_stored
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.import_moved_session",
        sqlite_profile_repair_admin_import_moved_session
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.import_moved_session.<locals>._do",
        sqlite_profile_repair_admin_import_moved_session_do
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_moved_session",
        sqlite_profile_repair_admin_delete_moved_session
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_moved_session.<locals>._do",
        sqlite_profile_repair_admin_delete_moved_session_do
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.rekey_legacy_main_sessions",
        sqlite_profile_repair_admin_rekey_legacy_main_sessions
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.rekey_legacy_main_sessions.<locals>._do",
        sqlite_profile_repair_admin_rekey_legacy_main_sessions_do
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_gateway_routing_rows",
        sqlite_profile_repair_admin_delete_gateway_routing_rows
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.delete_gateway_routing_rows.<locals>._do",
        sqlite_profile_repair_admin_delete_gateway_routing_rows_do
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.insert_gateway_routing_rows_if_absent",
        sqlite_profile_repair_admin_insert_gateway_routing_rows_if_absent
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.insert_gateway_routing_rows_if_absent.<locals>._do",
        sqlite_profile_repair_admin_insert_gateway_routing_rows_if_absent_do
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_telegram_topic_rows",
        sqlite_profile_repair_admin_relabel_telegram_topic_rows
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.relabel_telegram_topic_rows.<locals>._do",
        sqlite_profile_repair_admin_relabel_telegram_topic_rows_do
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.stale_legacy_receipt_ids",
        sqlite_profile_repair_admin_stale_legacy_receipt_ids
    ),
    code!(
        "persistence.sqlite.admin.profile_repair:SQLiteProfileRepairAdmin.key_profiles_for_chat",
        sqlite_profile_repair_admin_key_profiles_for_chat
    ),
];
