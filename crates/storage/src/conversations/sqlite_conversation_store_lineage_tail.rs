//! `persistence.sqlite.conversation._store.lineage_tail` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.lineage_tail:_shared_stamps_sql`
fn shared_stamps_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("SELECT DISTINCT timestamp FROM messages INDEXED BY idx_messages_session WHERE session_id IN (");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.lineage_tail:_placeholders",
                    Args::new([prefix.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(") AND timestamp BETWEEN ? AND ?");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.lineage_tail:_uid_holders_sql`
fn uid_holders_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str(
                "SELECT message_uid, absorbed_message_uids FROM messages WHERE session_id IN (",
            );
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.lineage_tail:_placeholders",
                    Args::new([prefix.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(") AND (message_uid IN (SELECT value FROM json_each(?)) OR absorbed_message_uids IS NOT NULL)");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.lineage_tail:_row_uids`
fn row_uids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple({
                    let mut all_4 = Vec::new();
                    all_4.push(item(world, &row, &text("message_uid")).await?);
                    all_4.extend(
                        world
                            .items(
                                &call(
                                    world,
                                    "persistence.sqlite.conversation._store.lineage_tail:_uid_list",
                                    Args::new([
                                        item(world, &row, &text("absorbed_message_uids")).await?
                                    ]),
                                )
                                .await?,
                            )
                            .await?,
                    );
                    all_4
                }),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let uid = thing_3;
                if !world.is_true(&uid).await? {
                    continue;
                }
                all_1.push(uid.clone());
            }
            all_1
        })
        .await
    })
}

/// `persistence.sqlite.conversation._store.lineage_tail:_read_suffix`
fn read_suffix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_ids = locals.take("session_ids");
        let start = locals.take("start");
        let display = locals.shared("display");
        let active_clause = locals.shared("active_clause");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(
                    world,
                    &session_ids,
                    &slice(world, start.clone(), Val::None, Val::None).await?,
                )
                .await?,
                item(
                    world,
                    &session_ids,
                    &slice(world, Val::None, start.clone(), Val::None).await?,
                )
                .await?,
            ]),
        )
        .await?;
        let suffix = Shared::of(part_1);
        let prefix = Shared::of(part_2);
        let read = world.closure(
            "persistence.sqlite.conversation._store.lineage_tail:_read_suffix.<locals>.read",
            &[],
            read_suffix_read,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("active_clause", &active_clause),
                ("display", &display),
                ("holder", &holder),
                ("prefix", &prefix),
                ("suffix", &suffix),
            ],
        );
        call(
            world,
            "persistence.sqlite.conversation._store.lineage_tail:_in_one_read",
            Args::new([holder.get(), read.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.lineage_tail:_read_suffix.<locals>.read`
fn read_suffix_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let active_clause = locals.shared("active_clause");
        let display = locals.shared("display");
        let holder = locals.shared("holder");
        let prefix = locals.shared("prefix");
        let suffix = locals.shared("suffix");
        let mut rows = world.call(&world.call(&conn, "execute", Args::new([call(world, "persistence.sqlite.conversation._store.lineage_tail:_lineage_rows_sql", Args::new([text("*"), suffix.get(), active_clause.get()])).await?, call(world, "builtins:tuple", Args::new([suffix.get()])).await?])).await?, "fetchall", Args::default()).await?;
        if world.is_true(&display.get()).await? {
            rows = call(
                world,
                "persistence.sqlite.conversation._store.lineage_tail:_with_removed_identities",
                Args::new([holder.get(), rows.clone(), suffix.get(), conn.clone()]),
            )
            .await?;
        }
        let stamps = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(item(world, &row, &text("timestamp")).await?);
            }
            all_1
        });
        if {
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &stamps).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let stamp = thing_7;
                if !contains(
                    world,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                    &call(world, "builtins:type", Args::new([stamp.clone()])).await?,
                )
                .await?
                {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        } {
            return Ok(Val::None);
        }
        let prefix_max = call(world, "builtins:max", Args::new([list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &prefix.get()).await?;
while let Some(thing_10) = each_9.next(world).await? {
let sid = thing_10;
all_8.push({ let first_11 = item(world, &world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.lineage_tail:_SEGMENT_MAX_ID_SQL").await?, Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?;
if world.is_true(&first_11).await? { first_11 } else { Val::Int(0) } });
}
all_8 })]).with("default", Val::Int(0))).await?;
        let shared = if world.is_true(&stamps).await? {
            set(world, { let mut all_12 = Vec::new();
let mut each_13 = Each::of(world, &world.call(&conn, "execute", Args::new([call(world, "persistence.sqlite.conversation._store.lineage_tail:_shared_stamps_sql", Args::new([prefix.get()])).await?, Val::tuple({ let mut all_15 = Vec::new();
all_15.extend(world.items(&prefix.get()).await?);
all_15.push(call(world, "builtins:min", Args::new([stamps.clone()])).await?);
all_15.push(call(world, "builtins:max", Args::new([stamps.clone()])).await?);
all_15 })])).await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
let found = thing_14;
all_12.push(item(world, &found, &Val::Int(0)).await?);
}
all_12 }).await?
        } else {
            call(world, "builtins:set", Args::default()).await?
        };
        let uids = world.call(&call(world, "builtins:set", Args::default()).await?, "union", Args::default().all(&call(world, "builtins:map", Args::new([world.look_up("persistence.sqlite.conversation._store.lineage_tail:_row_uids").await?, rows.clone()])).await?, world).await?).await?;
        let mut shared_uids = call(world, "builtins:set", Args::default()).await?;
        if world.is_true(&uids).await? {
            let mut each_16 = Each::of(world, &world.call(&conn, "execute", Args::new([call(world, "persistence.sqlite.conversation._store.lineage_tail:_uid_holders_sql", Args::new([prefix.get()])).await?, Val::tuple({ let mut all_18 = Vec::new();
all_18.extend(world.items(&prefix.get()).await?);
all_18.push(call(world, "json:dumps", Args::new([call(world, "builtins:sorted", Args::new([uids.clone()])).await?])).await?);
all_18 })])).await?).await?;
            while let Some(thing_17) = each_16.next(world).await? {
                let held = thing_17;
                shared_uids = change(
                    world,
                    Op::Or,
                    &shared_uids,
                    &op(
                        world,
                        Op::And,
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.lineage_tail:_row_uids",
                            Args::new([held.clone()]),
                        )
                        .await?,
                        &uids,
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(Val::tuple([
            rows.clone(),
            prefix_max.clone(),
            shared.clone(),
            shared_uids.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.lineage_tail:_reach`
fn reach(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let prefix_max = locals.take("prefix_max");
        let shared = locals.take("shared");
        let shared_uids = locals.take("shared_uids");
        let members = locals.take("members");
        let reached = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &rows).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
if !((contains(world, &shared, &item(world, &row, &text("timestamp")).await?).await?) || !(world.is_true(&world.call(&call(world, "persistence.sqlite.conversation._store.lineage_tail:_row_uids", Args::new([row.clone()])).await?, "isdisjoint", Args::new([shared_uids.clone()])).await?).await?)) { continue; }
all_1.push(item(world, &row, &text("id")).await?);
}
all_1 }).await?;
        let mut reach = call(
            world,
            "builtins:max",
            Args::new([reached.clone()]).with("default", Val::Int(0)),
        )
        .await?;
        let mut each_4 = Each::of(
            world,
            &world.call(&members, "values", Args::default()).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let ids = thing_5;
            if world
                .is_true(
                    &world
                        .call(&reached, "intersection", Args::new([ids.clone()]))
                        .await?,
                )
                .await?
            {
                reach = call(
                    world,
                    "builtins:max",
                    Args::new([reach.clone()]).all(&ids, world).await?,
                )
                .await?;
            }
        }
        call(
            world,
            "builtins:max",
            Args::new([prefix_max.clone(), reach.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.lineage_tail:slice_lineage_rows`
fn slice_lineage_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let first_ids = locals.take("first_ids");
        let sort_positions = locals.take("sort_positions");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let latest = locals.take("latest");
        let before_cursor = locals.take("before_cursor");
        let mut end = Val::None;
        let mut start = Val::None;
        if !before_cursor.is_none() {
            let durable_target = call(
                world,
                "builtins:int",
                Args::new([world.get(&before_cursor, "durable_id").await?]),
            )
            .await?;
            let exact = {
                let mut found_1 = None;
                let mut each_3 = Each::of(
                    world,
                    &call(world, "builtins:enumerate", Args::new([rows.clone()])).await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let idx = part_5;
                    let row = part_6;
                    if !(equal(
                        world,
                        &world
                            .call(
                                &first_ids,
                                "get",
                                Args::new([
                                    item(world, &row, &text("id")).await?,
                                    item(world, &row, &text("id")).await?,
                                ]),
                            )
                            .await?,
                        &durable_target,
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_1 = Some(idx.clone());
                    break 'search_2;
                }
                match found_1 {
                    Some(found_1) => found_1,
                    None => Val::None,
                }
            };
            if !exact.is_none() {
                end = exact.clone();
            } else {
                end = {
                    let mut found_7 = None;
                    let mut each_9 = Each::of(
                        world,
                        &call(world, "builtins:enumerate", Args::new([rows.clone()])).await?,
                    )
                    .await?;
                    'search_8: while let Some(thing_10) = each_9.next(world).await? {
                        let [part_11, part_12] = unpack(world, &thing_10).await?;
                        let idx = part_11;
                        let row = part_12;
                        if !(ordered(
                            world,
                            &world
                                .call(
                                    &sort_positions,
                                    "get",
                                    Args::new([
                                        item(world, &row, &text("id")).await?,
                                        item(world, &row, &text("id")).await?,
                                    ]),
                                )
                                .await?,
                            &world.get(&before_cursor, "position").await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?)
                        {
                            continue;
                        }
                        found_7 = Some(idx.clone());
                        break 'search_8;
                    }
                    match found_7 {
                        Some(found_7) => found_7,
                        None => call(world, "builtins:len", Args::new([rows.clone()])).await?,
                    }
                };
            }
            start = if limit.is_none() {
                Val::Int(0)
            } else {
                call(
                    world,
                    "builtins:max",
                    Args::new([Val::Int(0), op(world, Op::Sub, &end, &limit).await?]),
                )
                .await?
            };
            return Ok(Val::tuple([
                item(
                    world,
                    &rows,
                    &slice(world, start.clone(), end.clone(), Val::None).await?,
                )
                .await?,
                Val::Bool(ordered(world, &start, &Val::Int(0), std::cmp::Ordering::is_gt).await?),
            ]));
        }
        if (!limit.is_none()
            && (ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_lt).await?))
            || (ordered(world, &offset, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            return Ok(Val::tuple([
                if world.is_true(&latest).await? {
                    item(
                        world,
                        &item(
                            world,
                            &item(
                                world,
                                &item(
                                    world,
                                    &rows,
                                    &slice(world, Val::None, Val::None, Val::Int(-1)).await?,
                                )
                                .await?,
                                &slice(world, offset.clone(), Val::None, Val::None).await?,
                            )
                            .await?,
                            &slice(world, Val::None, limit.clone(), Val::None).await?,
                        )
                        .await?,
                        &slice(world, Val::None, Val::None, Val::Int(-1)).await?,
                    )
                    .await?
                } else {
                    item(
                        world,
                        &item(
                            world,
                            &rows,
                            &slice(world, offset.clone(), Val::None, Val::None).await?,
                        )
                        .await?,
                        &slice(world, Val::None, limit.clone(), Val::None).await?,
                    )
                    .await?
                },
                Val::Bool(false),
            ]));
        }
        if world.is_true(&latest).await? {
            end = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(0),
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                        &offset,
                    )
                    .await?,
                ]),
            )
            .await?;
            start = if limit.is_none() {
                Val::Int(0)
            } else {
                call(
                    world,
                    "builtins:max",
                    Args::new([Val::Int(0), op(world, Op::Sub, &end, &limit).await?]),
                )
                .await?
            };
            return Ok(Val::tuple([
                item(
                    world,
                    &rows,
                    &slice(world, start.clone(), end.clone(), Val::None).await?,
                )
                .await?,
                Val::Bool(ordered(world, &start, &Val::Int(0), std::cmp::Ordering::is_gt).await?),
            ]));
        }
        let selected = if limit.is_none() {
            item(
                world,
                &rows,
                &slice(world, offset.clone(), Val::None, Val::None).await?,
            )
            .await?
        } else {
            item(
                world,
                &rows,
                &slice(
                    world,
                    offset.clone(),
                    op(world, Op::Add, &offset, &limit).await?,
                    Val::None,
                )
                .await?,
            )
            .await?
        };
        let has_more = Val::Bool(
            !limit.is_none()
                && (ordered(
                    world,
                    &op(world, Op::Add, &offset, &limit).await?,
                    &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?),
        );
        Ok(Val::tuple([selected.clone(), has_more.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.lineage_tail:read_lineage_tail_page`
fn read_lineage_tail_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let display = locals.take("display");
        let active_clause = locals.take("active_clause");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let latest = locals.take("latest");
        let before_cursor = locals.take("before_cursor");
        if !world.is_true(&latest).await?
            || limit.is_none()
            || (ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
            || (ordered(world, &offset, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            return Ok(Val::None);
        }
        let mut take = Val::Int(1);
        let mut selected = Val::None;
        let mut has_more = Val::None;
        while ordered(
            world,
            &take,
            &call(world, "builtins:len", Args::new([session_ids.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let snapshot = call(
                world,
                "persistence.sqlite.conversation._store.lineage_tail:_read_suffix",
                Args::new([
                    holder.clone(),
                    session_ids.clone(),
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([session_ids.clone()])).await?,
                        &take,
                    )
                    .await?,
                ])
                .with("display", display.clone())
                .with("active_clause", active_clause.clone()),
            )
            .await?;
            if snapshot.is_none() {
                return Ok(Val::None);
            }
            let [part_1, part_2, part_3, part_4] = unpack(world, &snapshot).await?;
            let rows = part_1;
            let prefix_max = part_2;
            let shared = part_3;
            let shared_uids = part_4;
            let first_ids = NewDict::default().done();
            let sort_positions = NewDict::default().done();
            let members = NewDict::default().done();
            let deduped = call(
                world,
                "persistence.sqlite.conversation._store.lineage_tail:_dedupe_display_generations",
                Args::new([holder.clone(), rows.clone()])
                    .with("drop_removed", display.clone())
                    .with("first_ids", first_ids.clone())
                    .with("sort_positions", sort_positions.clone())
                    .with("members", members.clone()),
            )
            .await?;
            let reach = call(
                world,
                "persistence.sqlite.conversation._store.lineage_tail:_reach",
                Args::new([
                    rows.clone(),
                    prefix_max.clone(),
                    shared.clone(),
                    shared_uids.clone(),
                    members.clone(),
                ]),
            )
            .await?;
            let tail = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &deduped).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let row = thing_7;
                    if !(ordered(
                        world,
                        &item(
                            world,
                            &sort_positions,
                            &item(world, &row, &text("id")).await?,
                        )
                        .await?,
                        &reach,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_5.push(row.clone());
                }
                all_5
            });
            if before_cursor.is_none()
                || (ordered(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([world.get(&before_cursor, "durable_id").await?]),
                    )
                    .await?,
                    &reach,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                let [part_8, part_9] = unpack(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.lineage_tail:slice_lineage_rows",
                        Args::new([tail.clone(), first_ids.clone(), sort_positions.clone()])
                            .with("limit", limit.clone())
                            .with("offset", offset.clone())
                            .with("latest", Val::Bool(true))
                            .with("before_cursor", before_cursor.clone()),
                    )
                    .await?,
                )
                .await?;
                selected = part_8;
                has_more = part_9;
                if world.is_true(&has_more).await? {
                    return Ok(Val::tuple([
                        selected.clone(),
                        first_ids.clone(),
                        sort_positions.clone(),
                    ]));
                }
            }
            take = change(world, Op::Mul, &take, &Val::Int(2)).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.lineage_tail:_shared_stamps_sql",
        shared_stamps_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.lineage_tail:_uid_holders_sql",
        uid_holders_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.lineage_tail:_row_uids",
        row_uids
    ),
    code!(
        "persistence.sqlite.conversation._store.lineage_tail:_read_suffix",
        read_suffix
    ),
    code!(
        "persistence.sqlite.conversation._store.lineage_tail:_read_suffix.<locals>.read",
        read_suffix_read
    ),
    code!(
        "persistence.sqlite.conversation._store.lineage_tail:_reach",
        reach
    ),
    code!(
        "persistence.sqlite.conversation._store.lineage_tail:slice_lineage_rows",
        slice_lineage_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.lineage_tail:read_lineage_tail_page",
        read_lineage_tail_page
    ),
];
