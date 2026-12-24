//! `persistence.sqlite.housekeeping._settled_results` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.housekeeping._settled_results:_state`
fn state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let saved = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([world
                                .look_up(
                                    "persistence.sqlite.housekeeping._settled_results:STATE_KEY",
                                )
                                .await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let mut done_1 = block(async {
            let state = call(
                world,
                "json:loads",
                Args::new([item(world, &saved, &Val::Int(0)).await?]),
            )
            .await?;
            if (is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &state, &text("seq")).await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            )) && world
                .is_instance(
                    &item(world, &state, &text("marks")).await?,
                    &world.name("builtins:list")?,
                )
                .await?
                && {
                    let mut found_2 = true;
                    let mut each_4 = Each::of(
                        world,
                        &world
                            .call(
                                &item(world, &state, &text("waiting")).await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    'search_3: while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6, part_7] = unpack(world, &thing_5).await?;
                        let key = part_6;
                        let at = part_7;
                        if !(world
                            .is_true(&world.call(&key, "isdecimal", Args::default()).await?)
                            .await?
                            && (at.is_none()
                                || world
                                    .is_instance(
                                        &at,
                                        &Val::tuple([
                                            world.name("builtins:int")?,
                                            world.name("builtins:float")?,
                                        ]),
                                    )
                                    .await?))
                        {
                            found_2 = false;
                            break 'search_3;
                        }
                    }
                    found_2
                }
                && {
                    let mut found_8 = true;
                    let mut each_10 =
                        Each::of(world, &item(world, &state, &text("marks")).await?).await?;
                    'search_9: while let Some(thing_11) = each_10.next(world).await? {
                        let [part_12, part_13] = unpack(world, &thing_11).await?;
                        let at = part_12;
                        let top = part_13;
                        if !(world
                            .is_instance(
                                &at,
                                &Val::tuple([
                                    world.name("builtins:int")?,
                                    world.name("builtins:float")?,
                                ]),
                            )
                            .await?
                            && (is_same(
                                &call(world, "builtins:type", Args::new([top.clone()])).await?,
                                &world.name("builtins:int")?,
                            )))
                        {
                            found_8 = false;
                            break 'search_9;
                        }
                    }
                    found_8
                }
            {
                return Ok(Flow::Return(state.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_1 {
            let error_14 = error_14.clone();
            if takes(
                world,
                &error_14,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_15 = NewDict::default();
            new_15.put(text("marks"), list(vec![]));
            new_15.put(text("seq"), Val::Int(0));
            new_15.put(text("waiting"), NewDict::default().done());
            new_15.done()
        })
    })
}

/// `persistence.sqlite.housekeeping._settled_results:_due`
fn due(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let now = locals.take("now");
        let older_than = locals.take("older_than");
        let marks = item(world, &state, &text("marks")).await?;
        let aged = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &marks).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let mark = thing_3;
                if !(ordered(
                    world,
                    &item(world, &mark, &Val::Int(0)).await?,
                    &op(world, Op::Sub, &now, &older_than).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(mark.clone());
            }
            all_1
        });
        Ok(Val::tuple([
            Val::Bool(
                !world.is_true(&marks).await?
                    || (ordered(
                        world,
                        &op(
                            world,
                            Op::Sub,
                            &now,
                            &item(
                                world,
                                &item(world, &marks, &Val::Int(-1)).await?,
                                &Val::Int(0),
                            )
                            .await?,
                        )
                        .await?,
                        &world
                            .look_up(
                                "persistence.sqlite.housekeeping._settled_results:MARK_INTERVAL_S",
                            )
                            .await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?),
            ),
            if world.is_true(&aged).await? {
                item(world, &aged, &Val::Int(-1)).await?
            } else {
                Val::None
            },
        ]))
    })
}

/// `persistence.sqlite.housekeeping._settled_results:_ready_waiting`
fn ready_waiting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let now = locals.take("now");
        let older_than = locals.take("older_than");
        call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &item(world, &state, &text("waiting")).await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let key = part_4;
                    let at = part_5;
                    if !(!at.is_none()
                        && (ordered(
                            world,
                            &at,
                            &op(world, Op::Sub, &now, &older_than).await?,
                            std::cmp::Ordering::is_le,
                        )
                        .await?)
                        && (ordered(
                            world,
                            &call(world, "builtins:int", Args::new([key.clone()])).await?,
                            &item(world, &state, &text("seq")).await?,
                            std::cmp::Ordering::is_le,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(call(world, "builtins:int", Args::new([key.clone()])).await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping._settled_results:settled_results_due`
fn settled_results_due(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let older_than = locals.take("older_than");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "persistence.sqlite.housekeeping._settled_results:_state",
                    Args::new([conn.clone()]),
                )
                .await?,
                call(world, "time:time", Args::default()).await?,
            ]),
        )
        .await?;
        let state = part_1;
        let now = part_2;
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping._settled_results:_due",
                Args::new([state.clone(), now.clone(), older_than.clone()]),
            )
            .await?,
        )
        .await?;
        let mark_due = part_3;
        let aged = part_4;
        Ok({
            let first_6 = mark_due.clone();
            if world.is_true(&first_6).await? {
                first_6
            } else {
                {
                    let first_5 = Val::Bool(
                        !aged.is_none()
                            && (ordered(
                                world,
                                &item(world, &state, &text("seq")).await?,
                                &item(world, &aged, &Val::Int(1)).await?,
                                std::cmp::Ordering::is_lt,
                            )
                            .await?),
                    );
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([call(
                                world,
                                "persistence.sqlite.housekeeping._settled_results:_ready_waiting",
                                Args::new([state.clone(), now.clone(), older_than.clone()]),
                            )
                            .await?]),
                        )
                        .await?
                    }
                }
            }
        })
    })
}

/// `persistence.sqlite.housekeeping._settled_results:_record_mark`
fn record_mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let state = locals.take("state");
        let now = locals.take("now");
        let unsettled = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT seq FROM session_admissions WHERE status!='terminal' OR outcome=?"), Val::tuple([world.look_up("persistence.sqlite.housekeeping._settled_results:STEERING").await?])])).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let [part_4] = unpack(world, &thing_3).await?;
let seq = part_4;
all_1.push(call(world, "builtins:str", Args::new([seq.clone()])).await?);
}
all_1 }).await?;
        let waiting = item(world, &state, &text("waiting")).await?;
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([world.call(&waiting, "items", Args::default()).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            let key = part_7;
            let at = part_8;
            if contains(world, &unsettled, &key).await? {
                put_item(world, &waiting, &key, Val::None).await?;
            } else if at.is_none() {
                if world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([
                                            text("SELECT 1 FROM session_admissions WHERE seq=?"),
                                            Val::tuple([call(
                                                world,
                                                "builtins:int",
                                                Args::new([key.clone()]),
                                            )
                                            .await?]),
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
                    put_item(world, &waiting, &key, now.clone()).await?;
                } else {
                    remove_item(world, &waiting, &key).await?;
                }
            }
        }
        world
            .call(
                &waiting,
                "update",
                Args::new([world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([op(
                            world,
                            Op::Sub,
                            &unsettled,
                            &world.call(&waiting, "keys", Args::default()).await?,
                        )
                        .await?]),
                    )
                    .await?]),
            )
            .await?;
        world
            .call(
                &item(world, &state, &text("marks")).await?,
                "append",
                Args::new([list(vec![
                    now.clone(),
                    item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([text(
                                            "SELECT COALESCE(MAX(seq), 0) FROM session_admissions",
                                        )]),
                                    )
                                    .await?,
                                "fetchone",
                                Args::default(),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                ])]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping._settled_results:_compact`
fn compact(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let admission_id = locals.take("admission_id");
        let size = world.call(&world.call(&conn, "execute", Args::new([text("SELECT length(value) FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.housekeeping._settled_results:RESULT_PREFIX").await?, &admission_id).await?])])).await?, "fetchone", Args::default()).await?;
        if size.is_none() {
            return Ok(Val::Int(0));
        }
        let mut done_1 = block(async {
            call(
                world,
                "persistence.sqlite.housekeeping._settled_results:_compact_result",
                Args::new([conn.clone(), admission_id.clone()]),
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
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        item(world, &size, &Val::Int(0)).await
    })
}

/// `persistence.sqlite.housekeeping._settled_results:compact_settled_results`
fn compact_settled_results(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let older_than = locals.take("older_than");
        let max_rows = locals.shared("max_rows");
        let max_chars = locals.shared("max_chars");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(world, "time:time", Args::default()).await?,
                call(
                    world,
                    "persistence.sqlite.housekeeping._settled_results:_state",
                    Args::new([conn.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let now = part_1;
        let state = part_2;
        let before = call(world, "json:dumps", Args::new([state.clone()])).await?;
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping._settled_results:_due",
                Args::new([state.clone(), now.clone(), older_than.clone()]),
            )
            .await?,
        )
        .await?;
        let mark_due = part_3;
        let mut aged = part_4;
        if world.is_true(&mark_due).await? {
            call(
                world,
                "persistence.sqlite.housekeeping._settled_results:_record_mark",
                Args::new([conn.clone(), state.clone(), now.clone()]),
            )
            .await?;
            aged = item(
                world,
                &call(
                    world,
                    "persistence.sqlite.housekeeping._settled_results:_due",
                    Args::new([state.clone(), now.clone(), older_than.clone()]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
        }
        let [part_5, part_6, part_7, part_8] = unpack(
            world,
            &Val::tuple([
                item(world, &state, &text("waiting")).await?,
                Val::Int(0),
                Val::Int(0),
                Val::Int(0),
            ]),
        )
        .await?;
        let waiting = part_5;
        let visited = Shared::of(part_6);
        let compacted = Shared::of(part_7);
        let spent = Shared::of(part_8);
        let full = world.closure("persistence.sqlite.housekeeping._settled_results:compact_settled_results.<locals>.full", &[], compact_settled_results_full, vec![], &[("compacted", &compacted), ("max_chars", &max_chars), ("max_rows", &max_rows), ("spent", &spent), ("visited", &visited)]);
        let mut seq = Val::None;
        let mut size = Val::None;
        if !aged.is_none() {
            put_item(
                world,
                &state,
                &text("marks"),
                item(
                    world,
                    &item(world, &state, &text("marks")).await?,
                    &slice(
                        world,
                        world
                            .call(
                                &item(world, &state, &text("marks")).await?,
                                "index",
                                Args::new([aged.clone()]),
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
            let fresh = world.call(&world.call(&conn, "execute", Args::new([text("SELECT seq, admission_id FROM session_admissions WHERE seq>? AND seq<=? AND status='terminal' AND outcome IS NOT ? ORDER BY seq LIMIT ?"), Val::tuple([item(world, &state, &text("seq")).await?, item(world, &aged, &Val::Int(1)).await?, world.look_up("persistence.sqlite.housekeeping._settled_results:STEERING").await?, max_rows.get()])])).await?, "fetchall", Args::default()).await?;
            let mut each_9 = Each::of(world, &fresh).await?;
            let is_ended_16 = 'whole_13: {
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    seq = part_11;
                    let admission_id = part_12;
                    if world
                        .is_true(&world.call(&full, "__call__", Args::default()).await?)
                        .await?
                    {
                        break 'whole_13 false;
                    }
                    put_item(world, &state, &text("seq"), seq.clone()).await?;
                    if !contains(
                        world,
                        &waiting,
                        &call(world, "builtins:str", Args::new([seq.clone()])).await?,
                    )
                    .await?
                    {
                        visited.set(change(world, Op::Add, &visited.get(), &Val::Int(1)).await?);
                        if world
                            .is_true(&{
                                size = call(
                                    world,
                                    "persistence.sqlite.housekeeping._settled_results:_compact",
                                    Args::new([conn.clone(), admission_id.clone()]),
                                )
                                .await?;
                                size.clone()
                            })
                            .await?
                        {
                            let [part_14, part_15] = unpack(
                                world,
                                &Val::tuple([
                                    op(world, Op::Add, &compacted.get(), &Val::Int(1)).await?,
                                    op(world, Op::Add, &spent.get(), &size).await?,
                                ]),
                            )
                            .await?;
                            compacted.set(part_14);
                            spent.set(part_15);
                        }
                    }
                }
                true
            };
            if is_ended_16 {
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([fresh.clone()])).await?,
                    &max_rows.get(),
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    put_item(
                        world,
                        &state,
                        &text("seq"),
                        item(world, &aged, &Val::Int(1)).await?,
                    )
                    .await?;
                }
            }
        }
        let mut each_17 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping._settled_results:_ready_waiting",
                Args::new([state.clone(), now.clone(), older_than.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_18) = each_17.next(world).await? {
            seq = thing_18;
            if world
                .is_true(&world.call(&full, "__call__", Args::default()).await?)
                .await?
            {
                break;
            }
            visited.set(change(world, Op::Add, &visited.get(), &Val::Int(1)).await?);
            let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT admission_id, status='terminal' AND outcome IS NOT ? FROM session_admissions WHERE seq=?"), Val::tuple([world.look_up("persistence.sqlite.housekeeping._settled_results:STEERING").await?, seq.clone()])])).await?, "fetchone", Args::default()).await?;
            if !row.is_none()
                && !(world
                    .is_true(&item(world, &row, &Val::Int(1)).await?)
                    .await?)
            {
                let new_19 = Val::None;
                put_item(
                    world,
                    &waiting,
                    &call(world, "builtins:str", Args::new([seq.clone()])).await?,
                    new_19,
                )
                .await?;
                continue;
            }
            remove_item(
                world,
                &waiting,
                &call(world, "builtins:str", Args::new([seq.clone()])).await?,
            )
            .await?;
            if !row.is_none()
                && world
                    .is_true(&{
                        size = call(
                            world,
                            "persistence.sqlite.housekeeping._settled_results:_compact",
                            Args::new([conn.clone(), item(world, &row, &Val::Int(0)).await?]),
                        )
                        .await?;
                        size.clone()
                    })
                    .await?
            {
                let [part_20, part_21] = unpack(
                    world,
                    &Val::tuple([
                        op(world, Op::Add, &compacted.get(), &Val::Int(1)).await?,
                        op(world, Op::Add, &spent.get(), &size).await?,
                    ]),
                )
                .await?;
                compacted.set(part_20);
                spent.set(part_21);
            }
        }
        let after = call(world, "json:dumps", Args::new([state.clone()])).await?;
        if !equal(world, &after, &before).await? {
            world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value"), Val::tuple([world.look_up("persistence.sqlite.housekeeping._settled_results:STATE_KEY").await?, after.clone()])])).await?;
        }
        Ok(compacted.get())
    })
}

/// `persistence.sqlite.housekeeping._settled_results:compact_settled_results.<locals>.full`
fn compact_settled_results_full(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let compacted = locals.shared("compacted");
        let max_chars = locals.shared("max_chars");
        let max_rows = locals.shared("max_rows");
        let spent = locals.shared("spent");
        let visited = locals.shared("visited");
        Ok({
            let first_1 = Val::Bool(
                ordered(
                    world,
                    &visited.get(),
                    &max_rows.get(),
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    (ordered(
                        world,
                        &compacted.get(),
                        &Val::Int(0),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                        && (ordered(
                            world,
                            &spent.get(),
                            &max_chars.get(),
                            std::cmp::Ordering::is_ge,
                        )
                        .await?),
                )
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.housekeeping._settled_results:_state",
        state
    ),
    code!("persistence.sqlite.housekeeping._settled_results:_due", due),
    code!(
        "persistence.sqlite.housekeeping._settled_results:_ready_waiting",
        ready_waiting
    ),
    code!(
        "persistence.sqlite.housekeeping._settled_results:settled_results_due",
        settled_results_due
    ),
    code!(
        "persistence.sqlite.housekeeping._settled_results:_record_mark",
        record_mark
    ),
    code!(
        "persistence.sqlite.housekeeping._settled_results:_compact",
        compact
    ),
    code!(
        "persistence.sqlite.housekeeping._settled_results:compact_settled_results",
        compact_settled_results
    ),
    code!(
        "persistence.sqlite.housekeeping._settled_results:compact_settled_results.<locals>.full",
        compact_settled_results_full
    ),
];
