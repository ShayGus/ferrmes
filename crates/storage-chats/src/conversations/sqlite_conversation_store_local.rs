//! `persistence.sqlite.conversation._store.local` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.local:_policy_target`
fn policy_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut value = Val::None;
        let mut done_1 = block(async {
            value = call(world, "json:loads", Args::new([raw.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let entry = if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&value, "get", Args::new([text("entry")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&entry, "get", Args::new([text("session_id")]))
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.local:retire_local_receipts`
fn retire_local_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let targets = call(world, "builtins:set", Args::new([session_ids.clone()])).await?;
        if !world.is_true(&targets).await? {
            return Ok(Val::None);
        }
        let target_expr = call(
            world,
            "persistence.sqlite.conversation._store.local:local_policy_target_expr",
            Args::new([text("value")]),
        )
        .await?;
        let mut gone = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SELECT key FROM state_meta WHERE key GLOB ");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.local:LOCAL_POLICY_GLOB_LITERAL").await?, ' ', "").await?;
shown_4.push_str(" AND ");
shown_4 += &shown(world, &target_expr, ' ', "").await?;
shown_4.push_str(" IN (SELECT value FROM json_each(?))");
Val::from(shown_4) }, Val::tuple([call(world, "json:dumps", Args::new([call(world, "builtins:sorted", Args::new([targets.clone()])).await?])).await?])])).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_5] = unpack(world, &thing_3).await?;
                let key = part_5;
                all_1.push(key.clone());
            }
            all_1
        });
        gone = change(world, Op::Add, &gone, &list({ let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT key,value FROM state_meta WHERE key GLOB ?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.local:API_DECLARED_PREFIX").await?, &text("*")).await?])])).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let [part_9, part_10] = unpack(world, &thing_8).await?;
let key = part_9;
let value = part_10;
if !(contains(world, &targets, &value).await?) { continue; }
all_6.push(key.clone());
}
all_6 })).await?;
        gone = change(world, Op::Add, &gone, &list({ let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &targets).await?;
while let Some(thing_13) = each_12.next(world).await? {
let sid = thing_13;
all_11.push(op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.local:API_BINDING_PREFIX").await?, &sid).await?);
}
all_11 })).await?;
        world
            .call(
                &conn,
                "executemany",
                Args::new([
                    text("DELETE FROM state_meta WHERE key=?"),
                    list({
                        let mut all_14 = Vec::new();
                        let mut each_15 = Each::of(world, &gone).await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let key = thing_16;
                            all_14.push(Val::tuple([key.clone()]));
                        }
                        all_14
                    }),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.local:local_lineage_owner`
fn local_lineage_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT chat_id FROM sessions WHERE id=?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let owner = if world.is_true(&row).await? {
            item(world, &row, &Val::Int(0)).await?
        } else {
            Val::None
        };
        if !world.is_true(&owner).await? || (equal(world, &owner, &session_id).await?) {
            return Ok(session_id.clone());
        }
        let saved = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX").await?, &owner).await?])])).await?, "fetchone", Args::default()).await?;
        let mut lineage = Val::None;
        let mut done_1 = block(async {
            lineage = if world.is_true(&saved).await? {
                world
                    .call(
                        &call(
                            world,
                            "json:loads",
                            Args::new([item(world, &saved, &Val::Int(0)).await?]),
                        )
                        .await?,
                        "get",
                        Args::new([text("lineage")]),
                    )
                    .await?
            } else {
                Val::None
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(session_id.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&lineage, &world.name("builtins:list")?)
                .await?
                && (contains(world, &lineage, &session_id).await?)
            {
                owner.clone()
            } else {
                session_id.clone()
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.local:owned_lineage_ids`
fn owned_lineage_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        call(world, "builtins:list", Args::new([world.call(&world.name("builtins:dict")?, "fromkeys", Args::new([list({ let mut all_1 = Vec::new();
all_1.push(session_id.clone());
all_1.extend(world.items(&call(world, "persistence.sqlite.conversation._store.local:local_conversation_ids", Args::new([conn.clone(), session_id.clone()])).await?).await?);
all_1 })])).await?])).await
    })
}

/// `persistence.sqlite.conversation._store.local:local_conversation_ids`
fn local_conversation_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let owner = call(
            world,
            "persistence.sqlite.conversation._store.local:local_lineage_owner",
            Args::new([conn.clone(), session_id.clone()]),
        )
        .await?;
        let saved = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX").await?, &owner).await?])])).await?, "fetchone", Args::default()).await?;
        let mut lineage = Val::None;
        let mut done_1 = block(async {
            lineage = if world.is_true(&saved).await? {
                world
                    .call(
                        &call(
                            world,
                            "json:loads",
                            Args::new([item(world, &saved, &Val::Int(0)).await?]),
                        )
                        .await?,
                        "get",
                        Args::new([text("lineage")]),
                    )
                    .await?
            } else {
                Val::None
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    lineage = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if !(world
            .is_instance(&lineage, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(list(vec![session_id.clone()]));
        }
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        all_3.push(owner.clone());
                        all_3.extend(
                            world
                                .items(
                                    &world
                                        .iterator(&list({
                                            let mut all_4 = Vec::new();
                                            let mut each_5 = Each::of(world, &lineage).await?;
                                            while let Some(thing_6) = each_5.next(world).await? {
                                                let sid = thing_6;
                                                if !(world
                                                    .is_instance(&sid, &world.name("builtins:str")?)
                                                    .await?)
                                                {
                                                    continue;
                                                }
                                                all_4.push(sid.clone());
                                            }
                                            all_4
                                        }))
                                        .await?,
                                )
                                .await?,
                        );
                        all_3
                    })]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.local:local_lineage_index`
fn local_lineage_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:set", Args::default()).await?,
                NewDict::default().done(),
            ]),
        )
        .await?;
        let superseded = part_1;
        let heads = part_2;
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT value FROM state_meta WHERE ");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.local:LOCAL_LINEAGE_LEN_EXPR").await?, ' ', "").await?;
shown_3.push_str(" > 1");
Val::from(shown_3) }])).await?, "fetchall", Args::default()).await?;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6] = unpack(world, &thing_5).await?;
            let raw = part_6;
            let receipt = call(world, "json:loads", Args::new([raw.clone()])).await?;
            let [part_7, part_8] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&receipt, "get", Args::new([text("session_id")]))
                        .await?,
                    world
                        .call(&receipt, "get", Args::new([text("lineage")]))
                        .await?,
                ]),
            )
            .await?;
            let owner = part_7;
            let lineage = part_8;
            if !(world
                .is_instance(&owner, &world.name("builtins:str")?)
                .await?)
                || !({
                    let mut found_9 = true;
                    let mut each_11 = Each::of(world, &lineage).await?;
                    'search_10: while let Some(thing_12) = each_11.next(world).await? {
                        let sid = thing_12;
                        if !(world
                            .is_instance(&sid, &world.name("builtins:str")?)
                            .await?)
                        {
                            found_9 = false;
                            break 'search_10;
                        }
                    }
                    found_9
                })
            {
                continue;
            }
            let marks = world
                .call(
                    &text(","),
                    "join",
                    Args::new([op(
                        world,
                        Op::Mul,
                        &text("?"),
                        &call(world, "builtins:len", Args::new([lineage.clone()])).await?,
                    )
                    .await?]),
                )
                .await?;
            let ended = call(
                world,
                "builtins:dict",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    {
                                        let mut shown_13 = String::new();
                                        shown_13.push_str(
                                            "SELECT id,end_reason FROM sessions WHERE id IN (",
                                        );
                                        shown_13 += &shown(world, &marks, ' ', "").await?;
                                        shown_13.push_str(")");
                                        Val::from(shown_13)
                                    },
                                    lineage.clone(),
                                ]),
                            )
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            let starts = list({
                let mut all_14 = Vec::new();
                let mut each_15 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([lineage.clone()])).await?,
                )
                .await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let [part_17, part_18] = unpack(world, &thing_16).await?;
                    let i = part_17;
                    let sid = part_18;
                    if !((equal(world, &i, &Val::Int(0)).await?)
                        || (equal(
                            world,
                            &world
                                .call(
                                    &ended,
                                    "get",
                                    Args::new([item(
                                        world,
                                        &lineage,
                                        &op(world, Op::Sub, &i, &Val::Int(1)).await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            &text("session_reset"),
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_14.push(sid.clone());
                }
                all_14
            });
            world
                .call(
                    &superseded,
                    "update",
                    Args::new([item(
                        world,
                        &starts,
                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            let new_19 = Val::tuple([owner.clone(), lineage.clone()]);
            put_item(
                world,
                &heads,
                &item(world, &starts, &Val::Int(-1)).await?,
                new_19,
            )
            .await?;
        }
        Ok(Val::tuple([superseded.clone(), heads.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.local:_lineage_version`
fn lineage_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok(Val::tuple([
            world.get(&conn, "total_changes").await?,
            item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("PRAGMA main.data_version")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.local:_copy_lineage_index`
fn copy_lineage_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let [part_1, part_2] = unpack(world, &value).await?;
        let superseded = part_1;
        let heads = part_2;
        Ok(Val::tuple([
            call(world, "builtins:set", Args::new([superseded.clone()])).await?,
            {
                let new_3 = NewDict::default();
                let mut each_4 =
                    Each::of(world, &world.call(&heads, "items", Args::default()).await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let key = part_6;
                    let [part_8, part_9] = unpack(world, &part_7).await?;
                    let owner = part_8;
                    let lineage = part_9;
                    new_3.put(
                        key.clone(),
                        Val::tuple([
                            owner.clone(),
                            call(world, "builtins:list", Args::new([lineage.clone()])).await?,
                        ]),
                    );
                }
                new_3.done()
            },
        ]))
    })
}

/// `persistence.sqlite.conversation._store.local:_cached_local_lineage_index`
fn cached_local_lineage_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let conn = locals.take("conn");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world.get(&db, "__dict__").await?,
                    "setdefault",
                    Args::new([
                        text("_local_lineage_cache"),
                        Val::tuple([
                            call(
                                world,
                                "persistence.sqlite.conversation._store.local:OrderedDict",
                                Args::default(),
                            )
                            .await?,
                            call(world, "threading:Lock", Args::default()).await?,
                        ]),
                    ]),
                )
                .await?,
        )
        .await?;
        let cache = part_1;
        let lock = part_2;
        if world
            .is_true(&world.get(&conn, "in_transaction").await?)
            .await?
        {
            let scope_3 = lock.clone();
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world
                    .call(&cache, "pop", Args::new([conn.clone(), Val::None]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            return call(
                world,
                "persistence.sqlite.conversation._store.local:local_lineage_index",
                Args::new([conn.clone()]),
            )
            .await;
        }
        let version = call(
            world,
            "persistence.sqlite.conversation._store.local:_lineage_version",
            Args::new([conn.clone()]),
        )
        .await?;
        let scope_5 = lock.clone();
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            let saved = world.call(&cache, "get", Args::new([conn.clone()])).await?;
            if !saved.is_none()
                && (equal(world, &item(world, &saved, &Val::Int(0)).await?, &version).await?)
            {
                world
                    .call(&cache, "move_to_end", Args::new([conn.clone()]))
                    .await?;
                return Ok(Flow::Return(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.local:_copy_lineage_index",
                        Args::new([item(world, &saved, &Val::Int(1)).await?]),
                    )
                    .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let value = call(
            world,
            "persistence.sqlite.conversation._store.local:local_lineage_index",
            Args::new([conn.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.get(&conn, "in_transaction").await?)
            .await?)
            && (equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.local:_lineage_version",
                    Args::new([conn.clone()]),
                )
                .await?,
                &version,
            )
            .await?)
        {
            let scope_7 = lock.clone();
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                put_item(
                    world,
                    &cache,
                    &conn,
                    Val::tuple([version.clone(), value.clone()]),
                )
                .await?;
                world
                    .call(&cache, "move_to_end", Args::new([conn.clone()]))
                    .await?;
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([cache.clone()])).await?,
                    &Val::Int(8),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world
                        .call(
                            &cache,
                            "popitem",
                            Args::default().with("last", Val::Bool(false)),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_7, done_8).await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.local:_copy_lineage_index",
            Args::new([value.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.local:exclude_superseded_segments`
fn exclude_superseded_segments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let where_clauses = locals.take("where_clauses");
        let params = locals.take("params");
        let mut superseded = Val::None;
        let mut heads = Val::None;
        let scope_1 = world.call(&db, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            let [part_4, part_5] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.local:_cached_local_lineage_index",
                    Args::new([db.clone(), conn.clone()]),
                )
                .await?,
            )
            .await?;
            superseded = part_4;
            heads = part_5;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if world.is_true(&superseded).await? {
            world
                .call(
                    &where_clauses,
                    "append",
                    Args::new([text("s.id NOT IN (SELECT value FROM json_each(?))")]),
                )
                .await?;
            world
                .call(
                    &params,
                    "append",
                    Args::new([call(
                        world,
                        "json:dumps",
                        Args::new([call(
                            world,
                            "builtins:sorted",
                            Args::new([superseded.clone()]),
                        )
                        .await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(heads.clone())
    })
}

/// `persistence.sqlite.conversation._store.local:annotate_local_lineages`
fn annotate_local_lineages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sessions = locals.take("sessions");
        let heads = locals.take("heads");
        let mut each_1 = Each::of(world, &sessions).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let found = world
                .call(
                    &heads,
                    "get",
                    Args::new([{
                        let first_3 = world
                            .call(&row, "get", Args::new([text("_lineage_root_id")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            item(world, &row, &text("id")).await?
                        }
                    }]),
                )
                .await?;
            if !found.is_none() {
                put_item(
                    world,
                    &row,
                    &text("_lineage_ids"),
                    call(
                        world,
                        "builtins:list",
                        Args::new([world
                            .call(
                                &world.name("builtins:dict")?,
                                "fromkeys",
                                Args::new([list({
                                    let mut all_4 = Vec::new();
                                    all_4.extend(
                                        world
                                            .items(&item(world, &found, &Val::Int(1)).await?)
                                            .await?,
                                    );
                                    all_4.extend(
                                        world
                                            .items(&{
                                                let first_5 = world
                                                    .call(
                                                        &row,
                                                        "get",
                                                        Args::new([text("_lineage_ids")]),
                                                    )
                                                    .await?;
                                                if world.is_true(&first_5).await? {
                                                    first_5
                                                } else {
                                                    Val::tuple([])
                                                }
                                            })
                                            .await?,
                                    );
                                    all_4
                                })]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(sessions.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.local:_policy_target",
        policy_target
    ),
    code!(
        "persistence.sqlite.conversation._store.local:retire_local_receipts",
        retire_local_receipts
    ),
    code!(
        "persistence.sqlite.conversation._store.local:local_lineage_owner",
        local_lineage_owner
    ),
    code!(
        "persistence.sqlite.conversation._store.local:owned_lineage_ids",
        owned_lineage_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.local:local_conversation_ids",
        local_conversation_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.local:local_lineage_index",
        local_lineage_index
    ),
    code!(
        "persistence.sqlite.conversation._store.local:_lineage_version",
        lineage_version
    ),
    code!(
        "persistence.sqlite.conversation._store.local:_copy_lineage_index",
        copy_lineage_index
    ),
    code!(
        "persistence.sqlite.conversation._store.local:_cached_local_lineage_index",
        cached_local_lineage_index
    ),
    code!(
        "persistence.sqlite.conversation._store.local:exclude_superseded_segments",
        exclude_superseded_segments
    ),
    code!(
        "persistence.sqlite.conversation._store.local:annotate_local_lineages",
        annotate_local_lineages
    ),
];
