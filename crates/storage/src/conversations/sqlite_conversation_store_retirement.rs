//! `persistence.sqlite.conversation._store.retirement` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.retirement:retired_in`
fn retired_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        Ok(Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.retirement:RETIRED_PREFIX").await?, &session_id).await?])])).await?, "fetchone", Args::default()).await?.is_none()))
    })
}

/// `persistence.sqlite.conversation._store.retirement:create_conflict`
fn create_conflict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT 1 FROM sessions WHERE id=?"),
                                    Val::tuple([session_id.clone()]),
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
            return Ok(Val::tuple([
                text("session_exists"),
                text("Session already exists"),
            ]));
        }
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.retirement:retired_in",
                    Args::new([conn.clone(), session_id.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::tuple([
                text("session_deleted"),
                text("Session was deleted; its id cannot be reused"),
            ]));
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.retirement:_compact_result`
fn compact_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let result_prefix = world
            .look_up("persistence.sqlite.conversation._store.terminal:RESULT_PREFIX")
            .await?;
        let encode_result = world
            .look_up("persistence.sqlite.conversation._store.terminal:encode_result")
            .await?;
        let load_result = world
            .look_up("persistence.sqlite.conversation._store.terminal:load_result")
            .await?;
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([op(world, Op::Add, &result_prefix, &admission_id).await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if saved.is_none() {
            return Ok(Val::None);
        }
        let value = world
            .call(
                &load_result,
                "__call__",
                Args::new([item(world, &saved, &Val::Int(0)).await?]),
            )
            .await?;
        let result = world
            .call(&value, "get", Args::new([text("result")]))
            .await?;
        if world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?
        {
            put_item(world, &value, &text("result"), { let new_1 = NewDict::default();
new_1.all(&{ let new_2 = NewDict::default();
let mut each_3 = Each::of(world, &world.call(&result, "items", Args::default()).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let [part_5, part_6] = unpack(world, &thing_4).await?;
let k = part_5;
let v = part_6;
if !(!contains(world, &world.look_up("persistence.sqlite.conversation._store.retirement:_TRANSCRIPT_FIELDS").await?, &k).await?) { continue; }
new_2.put(k.clone(), v.clone());
}
new_2.done() }, world).await?;
new_1.put(text("messages"), list(vec![]));
new_1.done() }).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE state_meta SET value=? WHERE key=?"),
                    Val::tuple([
                        call(
                            world,
                            "persistence.sqlite.conversation._store.retirement:_json",
                            Args::new([world
                                .call(&encode_result, "__call__", Args::new([value.clone()]))
                                .await?]),
                        )
                        .await?,
                        op(world, Op::Add, &result_prefix, &admission_id).await?,
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.retirement:retire_terminal_receipts`
fn retire_terminal_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let media_root = locals.take("media_root");
        let admission_prefix = world
            .look_up("persistence.sqlite.conversation._store.terminal:ADMISSION_PREFIX")
            .await?;
        let worker_prefix = world
            .look_up("persistence.sqlite.conversation._store.terminal:WORKER_PREFIX")
            .await?;
        let identity_key = world
            .look_up("persistence.sqlite.conversation._store.terminal:identity_key")
            .await?;
        let mut raw = Val::None;
        let mut row = Val::None;
        let mut retire_media = Val::None;
        let mut receipts = Val::None;
        let mut closing = Val::None;
        let mut receipt = Val::None;
        let mut drop_annotation_pages = Val::None;
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sid = thing_2;
            let admissions = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT * FROM session_admissions WHERE target_session_id=?"),
                                Val::tuple([sid.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            let workers = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT * FROM worker_executions WHERE session_id=?"),
                                Val::tuple([sid.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            let states = op(
                world,
                Op::Sub,
                &set(world, {
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &list({
                            let mut all_6 = Vec::new();
                            all_6.extend(world.items(&admissions).await?);
                            all_6.extend(world.items(&workers).await?);
                            all_6
                        }),
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let r = thing_5;
                        all_3.push(item(world, &r, &text("status")).await?);
                    }
                    all_3
                })
                .await?,
                &set(world, vec![text("terminal")]).await?,
            )
            .await?;
            if world.is_true(&states).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.retirement:AuthorityRefusal",
                        Args::new([if contains(world, &states, &text("unknown")).await? {
                            text("unknown_execution")
                        } else {
                            text("session_busy")
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let mut each_7 = Each::of(world, &admissions).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                raw = thing_8;
                row = call(world, "builtins:dict", Args::new([raw.clone()])).await?;
                retire_media = world
                    .look_up("persistence.sqlite.conversation._store.media:retire_media")
                    .await?;
                world
                    .call(
                        &retire_media,
                        "__call__",
                        Args::new([
                            conn.clone(),
                            call(
                                world,
                                "json:loads",
                                Args::new([item(world, &row, &text("payload_json")).await?]),
                            )
                            .await?,
                            item(world, &row, &text("request_id")).await?,
                        ])
                        .with("media_root", media_root.clone()),
                    )
                    .await?;
                put_item(world, &row, &text("payload_json"), text("{}")).await?;
                put_item(world, &row, &text("lineage_json"), text("[]")).await?;
                put_item(
                    world,
                    &row,
                    &text("retired_at"),
                    call(world, "time:time", Args::default()).await?,
                )
                .await?;
                call(
                    world,
                    "persistence.sqlite.conversation._store.retirement:_compact_result",
                    Args::new([
                        conn.clone(),
                        item(world, &row, &text("admission_id")).await?,
                    ]),
                )
                .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                            Val::tuple([
                                op(
                                    world,
                                    Op::Add,
                                    &admission_prefix,
                                    &item(world, &row, &text("admission_id")).await?,
                                )
                                .await?,
                                call(
                                    world,
                                    "persistence.sqlite.conversation._store.retirement:_json",
                                    Args::new([row.clone()]),
                                )
                                .await?,
                            ]),
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                            Val::tuple([
                                world
                                    .call(
                                        &identity_key,
                                        "__call__",
                                        Args::new([
                                            item(world, &row, &text("principal_id")).await?,
                                            sid.clone(),
                                            item(world, &row, &text("request_id")).await?,
                                        ]),
                                    )
                                    .await?,
                                call(
                                    world,
                                    "json:dumps",
                                    Args::new([item(world, &row, &text("admission_id")).await?]),
                                )
                                .await?,
                            ]),
                        ]),
                    )
                    .await?;
            }
            let mut each_9 = Each::of(world, &workers).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                raw = thing_10;
                row = call(world, "builtins:dict", Args::new([raw.clone()])).await?;
                receipts = list({
                    let mut all_11 = Vec::new();
                    let mut each_12 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT sequence,payload_digest,result_json FROM worker_receipts WHERE execution_id=? ORDER BY sequence"), Val::tuple([item(world, &row, &text("execution_id")).await?])])).await?).await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let r = thing_13;
                        all_11.push(call(world, "builtins:dict", Args::new([r.clone()])).await?);
                    }
                    all_11
                });
                closing = call(
                    world,
                    "persistence.sqlite.conversation._store.retirement:admission_fingerprint",
                    Args::default()
                        .with("canonical_target", sid.clone())
                        .with("payload", {
                            let new_14 = NewDict::default();
                            new_14.put(text("operation"), text("execution.finish"));
                            new_14.put(text("payload"), NewDict::default().done());
                            new_14.done()
                        }),
                )
                .await?;
                let mut each_15 = Each::of(world, &receipts).await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    receipt = thing_16;
                    if !equal(
                        world,
                        &item(world, &receipt, &text("payload_digest")).await?,
                        &closing,
                    )
                    .await?
                    {
                        put_item(world, &receipt, &text("result_json"), Val::None).await?;
                    }
                }
                put_item(world, &row, &text("receipts"), receipts.clone()).await?;
                put_item(
                    world,
                    &row,
                    &text("retired_at"),
                    call(world, "time:time", Args::default()).await?,
                )
                .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("INSERT INTO state_meta(key,value) VALUES(?,?)"),
                            Val::tuple([
                                op(
                                    world,
                                    Op::Add,
                                    &worker_prefix,
                                    &item(world, &row, &text("execution_id")).await?,
                                )
                                .await?,
                                call(
                                    world,
                                    "persistence.sqlite.conversation._store.retirement:_json",
                                    Args::new([row.clone()]),
                                )
                                .await?,
                            ]),
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("DELETE FROM worker_receipts WHERE execution_id=?"),
                            Val::tuple([item(world, &row, &text("execution_id")).await?]),
                        ]),
                    )
                    .await?;
                drop_annotation_pages = world
                    .look_up("persistence.sqlite.workers._receipt:drop_annotation_pages")
                    .await?;
                world
                    .call(
                        &drop_annotation_pages,
                        "__call__",
                        Args::new([
                            conn.clone(),
                            item(world, &row, &text("execution_id")).await?,
                        ]),
                    )
                    .await?;
            }
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM worker_executions WHERE session_id=?"),
                        Val::tuple([sid.clone()]),
                    ]),
                )
                .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM session_admissions WHERE target_session_id=?"),
                        Val::tuple([sid.clone()]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.retirement:retire_sessions`
fn retire_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let expiring = locals.take("expiring");
        let media_root = locals.take("media_root");
        let retire_spillover = world
            .look_up("persistence.sqlite.conversation._store.media:retire_spillover")
            .await?;
        world
            .call(
                &retire_spillover,
                "__call__",
                Args::new([conn.clone(), session_ids.clone()]),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.retirement:retire_terminal_receipts",
            Args::new([conn.clone(), session_ids.clone()]).with("media_root", media_root.clone()),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.retirement:retire_mutation_receipts",
            Args::new([conn.clone(), session_ids.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.retirement:retire_routes",
            Args::new([conn.clone(), session_ids.clone()]).with("expiring", expiring.clone()),
        )
        .await?;
        let retire_local_receipts = world
            .look_up("persistence.sqlite.conversation._store.local:retire_local_receipts")
            .await?;
        world
            .call(
                &retire_local_receipts,
                "__call__",
                Args::new([conn.clone(), session_ids.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.retirement:retire_mutation_receipts`
fn retire_mutation_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        if !world.is_true(&session_ids).await? {
            return Ok(Val::None);
        }
        let named = world.call(&text(" OR "), "join", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.retirement:_RECEIPT_SESSION_PATHS").await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let path = thing_3;
all_1.push({ let mut shown_4 = String::new();
shown_4.push_str("json_extract(value,'");
shown_4 += &shown(world, &path, ' ', "").await?;
shown_4.push_str("') IN (SELECT value FROM json_each(?1))");
Val::from(shown_4) });
}
all_1 })])).await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("SELECT key,value FROM state_meta WHERE key GLOB 'gateway.mutation.v1.*' AND CASE WHEN json_valid(value) THEN (");
shown_5 += &shown(world, &named, ' ', "").await?;
shown_5.push_str(") END");
Val::from(shown_5) }, Val::tuple([call(world, "json:dumps", Args::new([call(world, "builtins:list", Args::new([session_ids.clone()])).await?])).await?])])).await?, "fetchall", Args::default()).await?;
        let mut each_6 = Each::of(world, &rows).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let key = part_8;
            let raw = part_9;
            let receipt = call(world, "json:loads", Args::new([raw.clone()])).await?;
            let result = world
                .call(&receipt, "get", Args::new([text("result")]))
                .await?;
            if world
                .is_instance(&result, &world.name("builtins:dict")?)
                .await?
                && {
                    let mut found_15 = false;
                    let mut each_17 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.retirement:_MUTATION_TRANSCRIPT_FIELDS").await?).await?;
                    'search_16: while let Some(thing_18) = each_17.next(world).await? {
                        let f = thing_18;
                        if contains(world, &result, &f).await? {
                            found_15 = true;
                            break 'search_16;
                        }
                    }
                    found_15
                }
            {
                put_item(world, &receipt, &text("result"), { let new_10 = NewDict::default();
let mut each_11 = Each::of(world, &world.call(&result, "items", Args::default()).await?).await?;
while let Some(thing_12) = each_11.next(world).await? {
let [part_13, part_14] = unpack(world, &thing_12).await?;
let k = part_13;
let v = part_14;
new_10.put(k.clone(), if contains(world, &world.look_up("persistence.sqlite.conversation._store.retirement:_MUTATION_TRANSCRIPT_FIELDS").await?, &k).await? { Val::None } else { v.clone() });
}
new_10.done() }).await?;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE state_meta SET value=? WHERE key=?"),
                            Val::tuple([
                                call(
                                    world,
                                    "persistence.sqlite.conversation._store.retirement:_json",
                                    Args::new([receipt.clone()]),
                                )
                                .await?,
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

/// `persistence.sqlite.conversation._store.retirement:_local_conversations`
fn local_conversations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let policy_prefix = world
            .look_up("persistence.sqlite.conversation._store.local:POLICY_PREFIX")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                NewDict::default().done(),
                call(world, "builtins:set", Args::default()).await?,
            ]),
        )
        .await?;
        let members = part_1;
        let derived = part_2;
        let mut receipt = Val::None;
        let mut each_3 = Each::of(
            world,
            &world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("SELECT value FROM state_meta WHERE key GLOB ?"),
                        Val::tuple([op(world, Op::Add, &policy_prefix, &text("*")).await?]),
                    ]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5] = unpack(world, &thing_4).await?;
            let raw = part_5;
            let mut done_6 = block(async {
                receipt = call(world, "json:loads", Args::new([raw.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(
                    world,
                    &error_7,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_6 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if !(world
                .is_instance(&receipt, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let [part_8, part_9] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&receipt, "get", Args::new([text("entry")]))
                        .await?,
                    world
                        .call(&receipt, "get", Args::new([text("lineage")]))
                        .await?,
                ]),
            )
            .await?;
            let entry = part_8;
            let lineage = part_9;
            let ids = call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(
                        world,
                        &list({
                            let mut all_13 = Vec::new();
                            all_13.push(
                                world
                                    .call(&receipt, "get", Args::new([text("session_id")]))
                                    .await?,
                            );
                            all_13.extend(
                                world
                                    .items(&if world
                                        .is_instance(&lineage, &world.name("builtins:list")?)
                                        .await?
                                    {
                                        lineage.clone()
                                    } else {
                                        list(vec![])
                                    })
                                    .await?,
                            );
                            all_13.push(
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
                            );
                            all_13
                        }),
                    )
                    .await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let x = thing_12;
                        if !(world.is_instance(&x, &world.name("builtins:str")?).await?) {
                            continue;
                        }
                        all_10.push(x.clone());
                    }
                    all_10
                })]),
            )
            .await?;
            world
                .call(
                    &members,
                    "update",
                    Args::new([world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([ids.clone(), ids.clone()]),
                        )
                        .await?]),
                )
                .await?;
            if world.is_true(&world.call(&call(world, "builtins:str", Args::new([{ let first_14 = world.call(&receipt, "get", Args::new([text("request_id")])).await?;
if world.is_true(&first_14).await? { first_14 } else { text("") } }])).await?, "startswith", Args::new([world.look_up("persistence.sqlite.conversation._store.retirement:_DERIVED_LOCAL_PREFIXES").await?])).await?).await? {
world.call(&derived, "update", Args::new([ids.clone()])).await?;
}
        }
        Ok(Val::tuple([members.clone(), derived.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.retirement:_derived_api_sessions`
fn derived_api_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("SELECT id FROM sessions WHERE ");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.retirement:_DERIVED_API_SQL").await?, ' ', "").await?;
shown_4.push_str(" AND id IN (SELECT value FROM json_each(?))");
Val::from(shown_4) }, Val::tuple([call(world, "json:dumps", Args::new([call(world, "builtins:list", Args::new([session_ids.clone()])).await?])).await?])])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &row, &Val::Int(0)).await?);
}
all_1 }).await
    })
}

/// `persistence.sqlite.conversation._store.retirement:retire_prunable`
fn retire_prunable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.shared("conn");
        let session_ids = locals.take("session_ids");
        let media_root = locals.take("media_root");
        let filter_quiet = locals.take("filter_quiet");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:set", Args::new([session_ids.clone()])).await?,
                call(
                    world,
                    "persistence.sqlite.conversation._store.retirement:_local_conversations",
                    Args::new([conn.get()]),
                )
                .await?,
            ]),
        )
        .await?;
        let swept = Shared::of(part_1);
        let [part_3, part_4] = unpack(world, &part_2).await?;
        let conversations = Shared::of(part_3);
        let mut derived = part_4;
        let removable = world.closure(
            "persistence.sqlite.conversation._store.retirement:retire_prunable.<locals>.removable",
            &[],
            retire_prunable_removable,
            vec![Param {
                name: "sid",
                kind: "",
                default: None,
            }],
            &[
                ("conn", &conn),
                ("conversations", &conversations),
                ("swept", &swept),
            ],
        );
        let mut quiet = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &session_ids).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let sid = thing_7;
                if !(world
                    .is_true(
                        &world
                            .call(&removable, "__call__", Args::new([sid.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_5.push(sid.clone());
            }
            all_5
        });
        if !filter_quiet.is_none() && world.is_true(&quiet).await? {
            while world.is_true(&quiet).await? {
                let filtered = world
                    .call(
                        &filter_quiet,
                        "__call__",
                        Args::new([conn.get(), quiet.clone()]),
                    )
                    .await?;
                let kept_set = call(world, "builtins:set", Args::new([filtered.clone()])).await?;
                let whole_ok = list({
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &filtered).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let sid = thing_10;
                        if !(world
                            .is_true(
                                &world
                                    .call(
                                        &kept_set,
                                        "issuperset",
                                        Args::new([world
                                            .call(
                                                &conversations.get(),
                                                "get",
                                                Args::new([sid.clone(), Val::tuple([sid.clone()])]),
                                            )
                                            .await?]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_8.push(sid.clone());
                    }
                    all_8
                });
                if equal(
                    world,
                    &call(world, "builtins:len", Args::new([whole_ok.clone()])).await?,
                    &call(world, "builtins:len", Args::new([quiet.clone()])).await?,
                )
                .await?
                {
                    quiet = whole_ok.clone();
                    break;
                }
                quiet = whole_ok.clone();
            }
        }
        derived = change(
            world,
            Op::Or,
            &derived,
            &call(
                world,
                "persistence.sqlite.conversation._store.retirement:_derived_api_sessions",
                Args::new([conn.get(), quiet.clone()]),
            )
            .await?,
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.retirement:retire_sessions",
            Args::new([conn.get(), quiet.clone()])
                .with(
                    "expiring",
                    list({
                        let mut all_11 = Vec::new();
                        let mut each_12 = Each::of(world, &quiet).await?;
                        while let Some(thing_13) = each_12.next(world).await? {
                            let sid = thing_13;
                            if !(!contains(world, &derived, &sid).await?) {
                                continue;
                            }
                            all_11.push(sid.clone());
                        }
                        all_11
                    }),
                )
                .with("media_root", media_root.clone()),
        )
        .await?;
        Ok(quiet.clone())
    })
}

/// `persistence.sqlite.conversation._store.retirement:retire_prunable.<locals>.removable`
fn retire_prunable_removable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sid = locals.take("sid");
        let conn = locals.shared("conn");
        let conversations = locals.shared("conversations");
        let swept = locals.shared("swept");
        let whole = world
            .call(
                &conversations.get(),
                "get",
                Args::new([sid.clone(), Val::tuple([sid.clone()])]),
            )
            .await?;
        Ok({
            let first_5 = world
                .call(&swept.get(), "issuperset", Args::new([whole.clone()]))
                .await?;
            if world.is_true(&first_5).await? {
                Val::Bool(
                    !({
                        let mut found_1 = false;
                        let mut each_3 = Each::of(world, &whole).await?;
                        'search_2: while let Some(thing_4) = each_3.next(world).await? {
                            let x = thing_4;
                            if world.is_true(&world.call(&world.call(&conn.get(), "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.retirement:_LIVE_LEDGER_SQL").await?, Val::tuple([x.clone(), x.clone()])])).await?, "fetchone", Args::default()).await?).await? {
found_1 = true;
break 'search_2;
}
                        }
                        found_1
                    }),
                )
            } else {
                first_5
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.retirement:entry_session_id`
fn entry_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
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
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&value, "get", Args::new([text("session_id")]))
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.retirement:_mark_retired`
fn mark_retired(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let expires = locals.take("expires");
        let fields = locals.take("fields");
        let value = {
            let new_1 = NewDict::default();
            new_1.put(
                text("retired_at"),
                call(world, "time:time", Args::default()).await?,
            );
            new_1.all(&fields, world).await?;
            new_1.done()
        };
        if world.is_true(&expires).await? {
            world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE json_valid(state_meta.value) AND json_extract(state_meta.value, '$.expires')"), Val::tuple([key.clone(), call(world, "json:dumps", Args::new([{ let new_2 = NewDict::default();
new_2.all(&value, world).await?;
new_2.put(text("expires"), Val::Bool(true));
new_2.done() }])).await?])])).await?;
        } else {
            world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=CASE WHEN NOT json_valid(state_meta.value) THEN json_remove(excluded.value, '$.own') WHEN json_extract(state_meta.value, '$.own') IS NOT NULL OR json_extract(state_meta.value, '$.expires') THEN excluded.value ELSE json_remove(excluded.value, '$.own') END"), Val::tuple([key.clone(), call(world, "json:dumps", Args::new([value.clone()])).await?])])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.retirement:retire_routes`
fn retire_routes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let mut expiring = locals.take("expiring");
        expiring = call(world, "builtins:set", Args::new([expiring.clone()])).await?;
        let mut each_1 = Each::of(world, &session_ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sid = thing_2;
            call(
                world,
                "persistence.sqlite.conversation._store.retirement:_mark_retired",
                Args::new([
                    conn.clone(),
                    op(
                        world,
                        Op::Add,
                        &world
                            .look_up(
                                "persistence.sqlite.conversation._store.retirement:RETIRED_PREFIX",
                            )
                            .await?,
                        &sid,
                    )
                    .await?,
                ])
                .with(
                    "expires",
                    Val::Bool(contains(world, &expiring, &sid).await?),
                )
                .with("own", Val::Bool(true)),
            )
            .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM state_meta WHERE key=?"),
                        Val::tuple([
                            op(world, Op::Add, &text("gateway.api.settings.v1."), &sid).await?
                        ]),
                    ]),
                )
                .await?;
            world.call(&conn, "execute", Args::new([text("DELETE FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.retirement:QUEUE_HOLD_PREFIX").await?, &sid).await?])])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM state_meta WHERE key=?"),
                        Val::tuple([
                            op(world, Op::Add, &text("codex.persistent_turn.v1."), &sid).await?
                        ]),
                    ]),
                )
                .await?;
            world.call(&conn, "execute", Args::new([text("DELETE FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.retirement:VIEWER_CLOSE_PREFIX").await?, &sid).await?])])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM state_meta WHERE key=?"),
                        Val::tuple([op(world, Op::Add, &text("gateway.prompts.v1."), &sid).await?]),
                    ]),
                )
                .await?;
            let outage_prefix = op(world, Op::Add, &op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.retirement:PROVIDER_OUTAGE_PREFIX").await?, &sid).await?, &text(":")).await?;
            world.call(&conn, "execute", Args::new([text("DELETE FROM state_meta WHERE key >= ? AND key < ? AND instr(substr(key, ?), ':') = 0"), Val::tuple({ let mut all_3 = Vec::new();
all_3.extend(world.items(&call(world, "persistence.sqlite.conversation._store.retirement:prefix_range", Args::new([outage_prefix.clone()])).await?).await?);
all_3.push(op(world, Op::Add, &call(world, "builtins:len", Args::new([outage_prefix.clone()])).await?, &Val::Int(1)).await?);
all_3 })])).await?;
        }
        if !world.is_true(&session_ids).await? {
            return Ok(Val::None);
        }
        world.call(&conn, "execute", Args::new([text("DELETE FROM gateway_routing WHERE json_valid(entry_json) AND json_extract(entry_json, '$.session_id') IN (SELECT value FROM json_each(?))"), Val::tuple([call(world, "json:dumps", Args::new([call(world, "builtins:list", Args::new([session_ids.clone()])).await?])).await?])])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.retirement:retired_in",
        retired_in
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:create_conflict",
        create_conflict
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:_compact_result",
        compact_result
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:retire_terminal_receipts",
        retire_terminal_receipts
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:retire_sessions",
        retire_sessions
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:retire_mutation_receipts",
        retire_mutation_receipts
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:_local_conversations",
        local_conversations
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:_derived_api_sessions",
        derived_api_sessions
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:retire_prunable",
        retire_prunable
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:retire_prunable.<locals>.removable",
        retire_prunable_removable
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:entry_session_id",
        entry_session_id
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:_mark_retired",
        mark_retired
    ),
    code!(
        "persistence.sqlite.conversation._store.retirement:retire_routes",
        retire_routes
    ),
];
