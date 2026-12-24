//! `persistence.sqlite.authority._admission_media` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._admission_media:_held_media_paths`
fn held_media_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let media_root = locals.take("media_root");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT status, request_id, json_extract(payload_json,\n            '$.attachments_v1.media', '$.native_text_v1.media', '$.api_turn_v1.media'),\n            CASE WHEN status!='terminal' AND request_id LIKE 'hosted:%'\n                 THEN CAST(json_extract(payload_json, '$.text') AS BLOB) END\n            FROM session_admissions WHERE status!='terminal'\n            OR json_type(payload_json, '$.api_turn_v1.media') IS NOT NULL")])).await?, "fetchall", Args::default()).await?;
        let held = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5, part_6] = unpack(world, &thing_2).await?;
            let status = part_3;
            let request_id = part_4;
            let encoded = part_5;
            let prompt = part_6;
            let [part_7, part_8, part_9] = unpack(
                world,
                &call(world, "json:loads", Args::new([encoded.clone()])).await?,
            )
            .await?;
            let attachments = part_7;
            let native = part_8;
            let api = part_9;
            let text_ = if prompt.is_none() {
                Val::None
            } else {
                world
                    .call(
                        &call(world, "builtins:bytes", Args::new([prompt.clone()])).await?,
                        "decode",
                        Args::new([text("utf-8"), text("surrogatepass")]),
                    )
                    .await?
            };
            let references = call(
                world,
                "builtins:list",
                Args::new([{
                    let first_10 = api.clone();
                    if world.is_true(&first_10).await? {
                        first_10
                    } else {
                        Val::tuple([])
                    }
                }]),
            )
            .await?;
            if !equal(world, &status, &text("terminal")).await? {
                world
                    .call(
                        &references,
                        "extend",
                        Args::new([{
                            let first_11 = attachments.clone();
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                Val::tuple([])
                            }
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &references,
                        "extend",
                        Args::new([{
                            let first_12 = native.clone();
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                Val::tuple([])
                            }
                        }]),
                    )
                    .await?;
                world.call(&references, "extend", Args::new([call(world, "persistence.sqlite.authority._admission_media:hosted_document_references", Args::new([request_id.clone(), { let new_13 = NewDict::default();
new_13.put(text("text"), text_.clone());
new_13.done() }, media_root.clone()])).await?])).await?;
            }
            world
                .call(
                    &held,
                    "update",
                    Args::new([list({
                        let mut all_14 = Vec::new();
                        let mut each_15 = Each::of(world, &references).await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let reference = thing_16;
                            all_14.push(item(world, &reference, &text("path")).await?);
                        }
                        all_14
                    })]),
                )
                .await?;
        }
        Ok(held.clone())
    })
}

/// `persistence.sqlite.authority._admission_media:_history_mentions`
fn history_mentions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let references = locals.take("references");
        let after_id = locals.take("after_id");
        let needles = NewDict::default().done();
        let mut tail = Val::None;
        let mut each_1 = Each::of(world, &references).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let reference = thing_2;
            let raw = item(world, &reference, &text("path")).await?;
            let mut each_3 = Each::of(world, &world.iterator(&list({ let mut all_5 = Vec::new();
let mut each_6 = Each::of(world, &Val::tuple([text("/"), text("\\")])).await?;
while let Some(thing_7) = each_6.next(world).await? {
let sep = thing_7;
all_5.push(op(world, Op::Add, &op(world, Op::Add, &item(world, &reference, &text("sha256")).await?, &sep).await?, &world.get(&call(world, "persistence.sqlite.authority._admission_media:Path", Args::new([raw.clone()])).await?, "name").await?).await?);
}
all_5 })).await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                tail = thing_4;
                let value_8 = raw.clone();
                put_item(world, &needles, &tail, value_8.clone()).await?;
                let new_9 = value_8.clone();
                put_item(
                    world,
                    &needles,
                    &item(
                        world,
                        &call(world, "json:dumps", Args::new([tail.clone()])).await?,
                        &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                    )
                    .await?,
                    new_9,
                )
                .await?;
            }
        }
        let prefixes = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(world, &references).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let reference_2 = thing_12;
                    all_10.push(item(world, &reference_2, &text("sha256")).await?);
                }
                all_10
            })
            .await?]),
        )
        .await?;
        let query = op(world, Op::Add, &text("WITH digests(value) AS MATERIALIZED (SELECT value FROM json_each(?)) SELECT content FROM messages WHERE EXISTS (SELECT 1 FROM digests WHERE instr(content, digests.value))"), &if world.is_true(&after_id).await? { text(" AND id>?") } else { text("") }).await?;
        let mentioned = call(world, "builtins:set", Args::default()).await?;
        let mut each_13 = Each::of(
            world,
            &world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        query.clone(),
                        Val::tuple({
                            let mut all_16 = Vec::new();
                            all_16.push(
                                call(world, "json:dumps", Args::new([prefixes.clone()])).await?,
                            );
                            all_16.extend(
                                world
                                    .items(&if world.is_true(&after_id).await? {
                                        Val::tuple([after_id.clone()])
                                    } else {
                                        Val::tuple([])
                                    })
                                    .await?,
                            );
                            all_16
                        }),
                    ]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15] = unpack(world, &thing_14).await?;
            let content = part_15;
            let text_ = if world
                .is_instance(&content, &world.name("builtins:bytes")?)
                .await?
            {
                world
                    .call(
                        &content,
                        "decode",
                        Args::new([text("utf-8"), text("replace")]),
                    )
                    .await?
            } else {
                call(world, "builtins:str", Args::new([content.clone()])).await?
            };
            world
                .call(
                    &mentioned,
                    "update",
                    Args::new([list({
                        let mut all_17 = Vec::new();
                        let mut each_18 = Each::of(
                            world,
                            &world.call(&needles, "items", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_19) = each_18.next(world).await? {
                            let [part_20, part_21] = unpack(world, &thing_19).await?;
                            let needle = part_20;
                            let raw_2 = part_21;
                            if !(contains(world, &text_, &needle).await?) {
                                continue;
                            }
                            all_17.push(raw_2.clone());
                        }
                        all_17
                    })]),
                )
                .await?;
        }
        Ok(mentioned.clone())
    })
}

/// `persistence.sqlite.authority._admission_media:history_mentions`
fn history_mentions_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let references = locals.take("references");
        let mut last_id = Val::None;
        let mut seen = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            world
                .call(&conn, "execute", Args::new([text("BEGIN")]))
                .await?;
            let done_4 = block(async {
                last_id = item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text("SELECT coalesce(max(id), 0) FROM messages")]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?;
                seen = call(
                    world,
                    "persistence.sqlite.authority._admission_media:_history_mentions",
                    Args::new([conn.clone(), references.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                if world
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
            done_4?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::tuple([last_id.clone(), seen.clone()]))
    })
}

/// `persistence.sqlite.authority._admission_media:unheld_media`
fn unheld_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let references = locals.shared("references");
        let after_id = locals.shared("after_id");
        let retain_history = locals.shared("retain_history");
        let media_root = locals.shared("media_root");
        let collect = world.closure(
            "persistence.sqlite.authority._admission_media:unheld_media.<locals>.collect",
            &[],
            unheld_media_collect,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("after_id", &after_id),
                ("media_root", &media_root),
                ("references", &references),
                ("retain_history", &retain_history),
            ],
        );
        world
            .call(&holder, "_execute_write", Args::new([collect.clone()]))
            .await
    })
}

/// `persistence.sqlite.authority._admission_media:unheld_media.<locals>.collect`
fn unheld_media_collect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let after_id = locals.shared("after_id");
        let media_root = locals.shared("media_root");
        let references = locals.shared("references");
        let retain_history = locals.shared("retain_history");
        let mut held = call(
            world,
            "persistence.sqlite.authority._admission_media:_held_media_paths",
            Args::new([conn.clone(), media_root.get()]),
        )
        .await?;
        if world.is_true(&retain_history.get()).await? {
            held = change(
                world,
                Op::Or,
                &held,
                &call(
                    world,
                    "persistence.sqlite.authority._admission_media:_history_mentions",
                    Args::new([conn.clone(), references.get()]).with("after_id", after_id.get()),
                )
                .await?,
            )
            .await?;
        }
        Ok(Val::tuple([
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &references.get()).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let reference = thing_3;
                    if !(!contains(world, &held, &item(world, &reference, &text("path")).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(reference.clone());
                }
                all_1
            }),
            held.clone(),
        ]))
    })
}

/// `persistence.sqlite.authority._admission_media:settled_media`
fn settled_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut rows = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT json_extract(payload_json, '$.attachments_v1.media', '$.native_text_v1.media')\n            FROM session_admissions WHERE status='terminal' AND (json_type(payload_json, '$.attachments_v1.media')\n            IS NOT NULL OR json_type(payload_json, '$.native_text_v1.media') IS NOT NULL)")])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        let media = list(vec![]);
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6] = unpack(world, &thing_5).await?;
            let encoded = part_6;
            let [part_7, part_8] = unpack(
                world,
                &call(world, "json:loads", Args::new([encoded.clone()])).await?,
            )
            .await?;
            let attachments = part_7;
            let native = part_8;
            world
                .call(
                    &media,
                    "append",
                    Args::new([op(
                        world,
                        Op::Add,
                        &{
                            let first_9 = attachments.clone();
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                list(vec![])
                            }
                        },
                        &{
                            let first_10 = native.clone();
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                list(vec![])
                            }
                        },
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(media.clone())
    })
}

/// `persistence.sqlite.authority._admission_media:record_retired_media`
fn record_retired_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let references = locals.shared("references");
        let retire_media = Shared::of(
            world
                .look_up("persistence.sqlite.conversation._store.media:retire_media")
                .await?,
        );
        world.call(&holder, "_execute_write", Args::new([world.closure("persistence.sqlite.authority._admission_media:record_retired_media.<locals>.<lambda>", &[], record_retired_media_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("references", &references), ("retire_media", &retire_media)])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_media:record_retired_media.<locals>.<lambda>`
fn record_retired_media_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let references = locals.shared("references");
        let retire_media = locals.shared("retire_media");
        Ok(world
            .call(
                &retire_media.get(),
                "__call__",
                Args::new([conn.clone(), {
                    let new_1 = NewDict::default();
                    new_1.put(text("attachments_v1"), {
                        let new_2 = NewDict::default();
                        new_2.put(
                            text("media"),
                            call(world, "builtins:list", Args::new([references.get()])).await?,
                        );
                        new_2.done()
                    });
                    new_1.done()
                }])
                .with("media_root", Val::None),
            )
            .await?)
    })
}

/// `persistence.sqlite.authority._admission_media:retired_candidates`
fn retired_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let kind = locals.take("kind");
        let prefix = world
            .look_up("persistence.sqlite.conversation._store.media:PREFIX")
            .await?;
        let spillover_prefix = world
            .look_up("persistence.sqlite.conversation._store.media:SPILLOVER_PREFIX")
            .await?;
        let mut rows = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            rows = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT key,value FROM state_meta WHERE key>=? AND key<?"),
                                call(
                                    world,
                                    "persistence.sqlite.authority._admission_media:prefix_range",
                                    Args::new([if equal(world, &kind, &text("media")).await? {
                                        prefix.clone()
                                    } else {
                                        spillover_prefix.clone()
                                    }]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &rows).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let key = part_7;
                let raw = part_8;
                all_4.push(Val::tuple([
                    key.clone(),
                    call(world, "json:loads", Args::new([raw.clone()])).await?,
                ]));
            }
            all_4
        }))
    })
}

/// `persistence.sqlite.authority._admission_media:drop_retired_candidates`
fn drop_retired_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let keys = locals.take("keys");
        let done = Shared::of(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &keys).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                all_1.push(Val::tuple([key.clone()]));
            }
            all_1
        }));
        world.call(&holder, "_execute_write", Args::new([world.closure("persistence.sqlite.authority._admission_media:drop_retired_candidates.<locals>.<lambda>", &[], drop_retired_candidates_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("done", &done)])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._admission_media:drop_retired_candidates.<locals>.<lambda>`
fn drop_retired_candidates_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let done = locals.shared("done");
        Ok(world
            .call(
                &conn,
                "executemany",
                Args::new([text("DELETE FROM state_meta WHERE key=?"), done.get()]),
            )
            .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._admission_media:_held_media_paths",
        held_media_paths
    ),
    code!(
        "persistence.sqlite.authority._admission_media:_history_mentions",
        history_mentions
    ),
    code!(
        "persistence.sqlite.authority._admission_media:history_mentions",
        history_mentions_2
    ),
    code!(
        "persistence.sqlite.authority._admission_media:unheld_media",
        unheld_media
    ),
    code!(
        "persistence.sqlite.authority._admission_media:unheld_media.<locals>.collect",
        unheld_media_collect
    ),
    code!(
        "persistence.sqlite.authority._admission_media:settled_media",
        settled_media
    ),
    code!(
        "persistence.sqlite.authority._admission_media:record_retired_media",
        record_retired_media
    ),
    code!(
        "persistence.sqlite.authority._admission_media:record_retired_media.<locals>.<lambda>",
        record_retired_media_lambda
    ),
    code!(
        "persistence.sqlite.authority._admission_media:retired_candidates",
        retired_candidates
    ),
    code!(
        "persistence.sqlite.authority._admission_media:drop_retired_candidates",
        drop_retired_candidates
    ),
    code!(
        "persistence.sqlite.authority._admission_media:drop_retired_candidates.<locals>.<lambda>",
        drop_retired_candidates_lambda
    ),
];
