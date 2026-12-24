//! `persistence.sqlite.gateway.hosted_room_policy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway.hosted_room_policy:_initialize_schema`
fn initialize_schema(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let capacity = locals.take("capacity");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.gateway.hosted_room_policy:_SCHEMA_DDL")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ddl = thing_2;
            world
                .call(&conn, "execute", Args::new([ddl.clone()]))
                .await?;
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_policy_capacity(singleton, max_active_events)\n        VALUES (1, ?) ON CONFLICT(singleton) DO UPDATE SET\n        max_active_events=MAX(max_active_events, excluded.max_active_events)"), Val::tuple([capacity.clone()])])).await?;
        call(world, "builtins:int", Args::new([item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT max_active_events FROM hosted_room_policy_capacity WHERE singleton=1")])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row`
fn event_from_room_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let event_from_row = world
            .look_up("persistence.sqlite.gateway.hosted_rooms:_event_from_row")
            .await?;
        world
            .call(&event_from_row, "__call__", Args::new([row.clone()]))
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_text`
fn text_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mapping = locals.take("mapping");
        let key = locals.take("key");
        call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&mapping, "get", Args::new([key.clone()]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_require_room`
fn require_room(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        if world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM hosted_rooms WHERE room_id=?"),
                            Val::tuple([room_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:RoomNotFoundError",
                    Args::new([text("hosted room not found")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_settled_message`
fn settled_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let discussion_event_id = locals.take("discussion_event_id");
        let message_event_id = locals.take("message_event_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_policy:_ROOM_EVENT_COLUMNS").await?, ' ', "").await?;
shown_1.push_str(" FROM hosted_room_events WHERE room_id=? AND event_id=?");
Val::from(shown_1) }, Val::tuple([room_id.clone(), message_event_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        let event = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row",
            Args::new([row.clone()]),
        )
        .await?;
        if (!equal(
            world,
            &item(world, &event, &text("kind")).await?,
            &text("message.member"),
        )
        .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_text",
                    Args::new([
                        item(world, &event, &text("payload")).await?,
                        text("discussion_event_id"),
                    ]),
                )
                .await?,
                &discussion_event_id,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(event.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_settled_source_users`
fn settled_source_users(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let thread_id = locals.take("thread_id");
        let events = locals.take("events");
        let source_ids = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&events, "values", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let event = thing_3;
                if !((equal(
                    world,
                    &item(world, &event, &text("kind")).await?,
                    &text("turn.settled"),
                )
                .await?)
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &event, &text("payload")).await?,
                                    "get",
                                    Args::new([text("passed")]),
                                )
                                .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_1.push(
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_policy:_text",
                        Args::new([
                            item(world, &event, &text("payload")).await?,
                            text("discussion_event_id"),
                        ]),
                    )
                    .await?,
                );
            }
            all_1
        })
        .await?;
        world
            .call(
                &source_ids,
                "difference_update",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(
                        world,
                        &world.call(&events, "values", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let event = thing_6;
                        all_4.push(
                            call(
                                world,
                                "persistence.sqlite.gateway.hosted_room_policy:_text",
                                Args::new([event.clone(), text("event_id")]),
                            )
                            .await?,
                        );
                    }
                    all_4
                })]),
            )
            .await?;
        if !world.is_true(&source_ids).await? {
            return Ok(list(vec![]));
        }
        let sources = list(vec![]);
        let ids = call(world, "builtins:sorted", Args::new([source_ids.clone()])).await?;
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([ids.clone()])).await?,
                    Val::Int(500),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let offset = thing_8;
            let batch = item(
                world,
                &ids,
                &slice(
                    world,
                    offset.clone(),
                    op(world, Op::Add, &offset, &Val::Int(500)).await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
            let placeholders = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(world, &batch).await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let _unused = thing_11;
                            all_9.push(text("?"));
                        }
                        all_9
                    })]),
                )
                .await?;
            let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("SELECT ");
shown_12 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_policy:_ROOM_EVENT_COLUMNS").await?, ' ', "").await?;
shown_12.push_str(" FROM hosted_room_events WHERE room_id=? AND kind='message.user' AND json_extract(payload_json, '$.thread_id')=? AND event_id IN (");
shown_12 += &shown(world, &placeholders, ' ', "").await?;
shown_12.push_str(")");
Val::from(shown_12) }, Val::tuple({ let mut all_13 = Vec::new();
all_13.push(room_id.clone());
all_13.push(thread_id.clone());
all_13.extend(world.items(&batch).await?);
all_13 })])).await?, "fetchall", Args::default()).await?;
            world.call(&sources, "extend", Args::new([list({ let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &rows).await?;
while let Some(thing_16) = each_15.next(world).await? {
let row = thing_16;
all_14.push(call(world, "persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row", Args::new([row.clone()])).await?);
}
all_14 })])).await?;
        }
        Ok(sources.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_store_active_event`
fn store_active_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let event = locals.take("event");
        let thread_id = locals.take("thread_id");
        let discussion_event_id = locals.take("discussion_event_id");
        world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO hosted_room_policy_events(\n               room_id, thread_id, discussion_event_id, seq, event_json\n           ) VALUES (?, ?, ?, ?, ?)"), Val::tuple([item(world, &event, &text("room_id")).await?, thread_id.clone(), discussion_event_id.clone(), call(world, "builtins:int", Args::new([item(world, &event, &text("seq")).await?])).await?, call(world, "persistence.sqlite.gateway.hosted_room_policy:compact_json", Args::new([call(world, "builtins:dict", Args::new([event.clone()])).await?])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_store_transcript_event`
fn store_transcript_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let event = locals.take("event");
        let thread_id = locals.take("thread_id");
        let settled_seq = locals.take("settled_seq");
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_policy_transcript(\n               room_id, thread_id, seq, kind, settled_seq\n           ) VALUES (?, ?, ?, ?, ?)\n           ON CONFLICT(room_id, thread_id, seq) DO UPDATE SET\n               settled_seq=COALESCE(excluded.settled_seq, hosted_room_policy_transcript.settled_seq)"), Val::tuple([item(world, &event, &text("room_id")).await?, thread_id.clone(), call(world, "builtins:int", Args::new([item(world, &event, &text("seq")).await?])).await?, call(world, "builtins:str", Args::new([item(world, &event, &text("kind")).await?])).await?, settled_seq.clone()])])).await?;
        if contains(
            world,
            &set(world, vec![text("message.user"), text("message.member")]).await?,
            &item(world, &event, &text("kind")).await?,
        )
        .await?
        {
            let cutoff = world.call(&world.call(&conn, "execute", Args::new([text("SELECT seq FROM hosted_room_policy_transcript\n               WHERE room_id=? AND thread_id=? AND kind IN ('message.user', 'message.member')\n               ORDER BY seq DESC LIMIT 1 OFFSET ?"), Val::tuple([item(world, &event, &text("room_id")).await?, thread_id.clone(), op(world, Op::Sub, &world.look_up("persistence.sqlite.gateway.hosted_room_policy:MAX_THREAD_TRANSCRIPT_EVENTS").await?, &Val::Int(1)).await?])])).await?, "fetchone", Args::default()).await?;
            if !cutoff.is_none() {
                world.call(&conn, "execute", Args::new([text("DELETE FROM hosted_room_policy_transcript WHERE room_id=? AND thread_id=? AND seq<?"), Val::tuple([item(world, &event, &text("room_id")).await?, thread_id.clone(), call(world, "builtins:int", Args::new([item(world, &cutoff, &text("seq")).await?])).await?])])).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_with_historical_rosters`
fn with_historical_rosters(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let events = locals.take("events");
        if !world.is_true(&events).await? {
            return Ok(events.clone());
        }
        let changes = call(world, "builtins:iter", Args::new([world.call(&conn, "execute", Args::new([text("SELECT seq, payload_json FROM hosted_room_events\n        WHERE room_id=? AND kind='room.members_changed' AND seq>? ORDER BY seq"), Val::tuple([room_id.clone(), item(world, &item(world, &events, &Val::Int(0)).await?, &text("seq")).await?])])).await?])).await?;
        let mut change_ = call(
            world,
            "builtins:next",
            Args::new([changes.clone(), Val::None]),
        )
        .await?;
        let mut previous = if !change_.is_none() {
            item(
                world,
                &call(
                    world,
                    "json:loads",
                    Args::new([item(world, &change_, &text("payload_json")).await?]),
                )
                .await?,
                &text("previous_members"),
            )
            .await?
        } else {
            Val::None
        };
        let result = list(vec![]);
        let mut each_1 = Each::of(world, &events).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let event = thing_2;
            while !change_.is_none()
                && (ordered(
                    world,
                    &item(world, &change_, &text("seq")).await?,
                    &item(world, &event, &text("seq")).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                change_ = call(
                    world,
                    "builtins:next",
                    Args::new([changes.clone(), Val::None]),
                )
                .await?;
                previous = if !change_.is_none() {
                    item(
                        world,
                        &call(
                            world,
                            "json:loads",
                            Args::new([item(world, &change_, &text("payload_json")).await?]),
                        )
                        .await?,
                        &text("previous_members"),
                    )
                    .await?
                } else {
                    Val::None
                };
            }
            world
                .call(
                    &result,
                    "append",
                    Args::new([if !previous.is_none() {
                        {
                            let new_3 = NewDict::default();
                            new_3.all(&event, world).await?;
                            new_3.put(text("_historical_members"), previous.clone());
                            new_3.done()
                        }
                    } else {
                        event.clone()
                    }]),
                )
                .await?;
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_discussion_events`
fn discussion_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let thread_id = locals.take("thread_id");
        let discussion_event_id = locals.take("discussion_event_id");
        let bound_error = locals.take("bound_error");
        let max_active_events = locals.take("max_active_events");
        let active_rows = list(vec![]);
        let mut rows = Val::None;
        let mut each_1 = Each::of(world, &Val::tuple([Val::tuple([Val::Int(0), max_active_events.clone()]), Val::tuple([Val::Int(1), world.look_up("persistence.sqlite.gateway.hosted_room_policy:MAX_ACTIVE_RETRY_RECEIPTS").await?])])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let receipts = part_3;
            let bound = part_4;
            rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT event_json FROM hosted_room_policy_events\n               WHERE room_id=? AND discussion_event_id=?\n                 AND (json_extract(event_json, '$.kind') = 'turn.deferred') = ?\n               ORDER BY seq LIMIT ?"), Val::tuple([room_id.clone(), discussion_event_id.clone(), receipts.clone(), op(world, Op::Add, &bound, &Val::Int(1)).await?])])).await?, "fetchall", Args::default()).await?;
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &bound,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_policy:PolicyProjectionError",
                        Args::new([bound_error.clone()]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(&active_rows, "extend", Args::new([rows.clone()]))
                .await?;
        }
        let max_transcript_policy_events = call(world, "builtins:min", Args::new([op(world, Op::Sub, &op(world, Op::Pow, &Val::Int(2), &Val::Int(63)).await?, &Val::Int(2)).await?, op(world, Op::Mul, &world.look_up("persistence.sqlite.gateway.hosted_room_policy:MAX_THREAD_TRANSCRIPT_EVENTS").await?, &op(world, Op::Add, &op(world, Op::Add, &max_active_events, &world.look_up("persistence.sqlite.gateway.hosted_room_policy:MAX_ACTIVE_RETRY_RECEIPTS").await?).await?, &Val::Int(2)).await?).await?])).await?;
        rows = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_policy:_TRANSCRIPT_EVENTS_SQL").await?, Val::tuple([room_id.clone(), thread_id.clone(), room_id.clone(), thread_id.clone(), room_id.clone(), op(world, Op::Add, &max_transcript_policy_events, &Val::Int(1)).await?])])).await?, "fetchall", Args::default()).await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([rows.clone()])).await?,
            &max_transcript_policy_events,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:PolicyProjectionError",
                    Args::new([text("thread policy transcript exceeded its bound")]),
                )
                .await?,
            )
            .await);
        }
        let events_by_seq = {
            let new_5 = NewDict::default();
            let mut each_6 = Each::of(world, &Val::tuple({ let mut all_8 = Vec::new();
all_8.extend(world.items(&call(world, "builtins:map", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row").await?, rows.clone()])).await?).await?);
all_8.extend(world.items(&world.iterator(&list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &active_rows).await?;
while let Some(thing_11) = each_10.next(world).await? {
let row = thing_11;
all_9.push(call(world, "json:loads", Args::new([item(world, &row, &text("event_json")).await?])).await?);
}
all_9 })).await?).await?);
all_8 })).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let event_2 = thing_7;
                new_5.put(
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &event_2, &text("seq")).await?]),
                    )
                    .await?,
                    event_2.clone(),
                );
            }
            new_5.done()
        };
        let mut each_12 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.gateway.hosted_room_policy:_settled_source_users",
                Args::new([conn.clone()])
                    .with("room_id", room_id.clone())
                    .with("thread_id", thread_id.clone())
                    .with("events", events_by_seq.clone()),
            )
            .await?,
        )
        .await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let event = thing_13;
            let new_14 = event.clone();
            put_item(
                world,
                &events_by_seq,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &event, &text("seq")).await?]),
                )
                .await?,
                new_14,
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_with_historical_rosters",
            Args::new([
                conn.clone(),
                room_id.clone(),
                list({
                    let mut all_15 = Vec::new();
                    let mut each_16 = Each::of(
                        world,
                        &call(world, "builtins:sorted", Args::new([events_by_seq.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_17) = each_16.next(world).await? {
                        let seq = thing_17;
                        all_15.push(item(world, &events_by_seq, &seq).await?);
                    }
                    all_15
                }),
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_apply_user_message`
fn apply_user_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let event = locals.take("event");
        let payload = locals.take("payload");
        let room_id = call(
            world,
            "builtins:str",
            Args::new([item(world, &event, &text("room_id")).await?]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_text",
                    Args::new([payload.clone(), text("thread_id")]),
                )
                .await?,
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_text",
                    Args::new([event.clone(), text("event_id")]),
                )
                .await?,
            ]),
        )
        .await?;
        let thread_id = part_1;
        let event_id = part_2;
        if !world.is_true(&thread_id).await? || !world.is_true(&event_id).await? {
            return Ok(Val::None);
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_policy_threads(\n               room_id, thread_id, discussion_event_id, latest_user_seq, completed\n           ) VALUES (?, ?, ?, ?, 0)\n           ON CONFLICT(room_id, thread_id) DO UPDATE SET\n               discussion_event_id=excluded.discussion_event_id,\n               latest_user_seq=excluded.latest_user_seq, completed=0"), Val::tuple([room_id.clone(), thread_id.clone(), event_id.clone(), call(world, "builtins:int", Args::new([item(world, &event, &text("seq")).await?])).await?])])).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_store_active_event",
            Args::new([conn.clone()])
                .with("event", event.clone())
                .with("thread_id", thread_id.clone())
                .with("discussion_event_id", event_id.clone()),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_store_transcript_event",
            Args::new([conn.clone()])
                .with("event", event.clone())
                .with("thread_id", thread_id.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_apply_discussion_event`
fn apply_discussion_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let event = locals.take("event");
        let payload = locals.take("payload");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &event, &text("room_id")).await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &event, &text("seq")).await?]),
                )
                .await?,
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_text",
                    Args::new([event.clone(), text("kind")]),
                )
                .await?,
            ]),
        )
        .await?;
        let room_id = part_1;
        let seq = part_2;
        let kind = part_3;
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_text",
                    Args::new([payload.clone(), text("thread_id")]),
                )
                .await?,
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_text",
                    Args::new([payload.clone(), text("discussion_event_id")]),
                )
                .await?,
            ]),
        )
        .await?;
        let thread_id = part_4;
        let discussion_event_id = part_5;
        if !world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM hosted_room_policy_events WHERE room_id=? AND discussion_event_id=? LIMIT 1"), Val::tuple([room_id.clone(), discussion_event_id.clone()])])).await?, "fetchone", Args::default()).await?.is_none() {
call(world, "persistence.sqlite.gateway.hosted_room_policy:_store_active_event", Args::new([conn.clone()]).with("event", event.clone()).with("thread_id", thread_id.clone()).with("discussion_event_id", discussion_event_id.clone())).await?;
}
        if !contains(
            world,
            &world
                .look_up("persistence.sqlite.gateway.hosted_room_policy:_TERMINAL_KINDS")
                .await?,
            &kind,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let task_id = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_text",
            Args::new([payload.clone(), text("task_id")]),
        )
        .await?;
        let execution_generation = if equal(world, &kind, &text("turn.deferred")).await? {
            call(
                world,
                "builtins:int",
                Args::new([{
                    let first_6 = world
                        .call(&payload, "get", Args::new([text("execution_generation")]))
                        .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?
        } else {
            Val::Int(0)
        };
        if world.is_true(&task_id).await? {
            world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO hosted_room_policy_publications(\n                   room_id, task_id, kind, execution_generation, seq\n               ) VALUES (?, ?, ?, ?, ?)"), Val::tuple([room_id.clone(), task_id.clone(), kind.clone(), execution_generation.clone(), seq.clone()])])).await?;
        }
        let member_id = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_text",
            Args::new([payload.clone(), text("member_id")]),
        )
        .await?;
        let mut seen_through_seq = call(
            world,
            "builtins:int",
            Args::new([{
                let first_7 = world
                    .call(&payload, "get", Args::new([text("seen_through_seq")]))
                    .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        if (equal(world, &kind, &text("turn.settled")).await?)
            && world
                .is_true(
                    &world
                        .call(&payload, "get", Args::new([text("message_event_id")]))
                        .await?,
                )
                .await?
        {
            let committed = call(
                world,
                "persistence.sqlite.gateway.hosted_room_policy:_settled_message",
                Args::new([
                    conn.clone(),
                    room_id.clone(),
                    discussion_event_id.clone(),
                    item(world, &payload, &text("message_event_id")).await?,
                ]),
            )
            .await?;
            if !committed.is_none() {
                seen_through_seq = call(
                    world,
                    "builtins:max",
                    Args::new([
                        seen_through_seq.clone(),
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &committed, &text("seq")).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_store_transcript_event",
                    Args::new([conn.clone()])
                        .with("event", committed.clone())
                        .with("thread_id", thread_id.clone())
                        .with("settled_seq", seq.clone()),
                )
                .await?;
            }
        } else {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_policy:_store_transcript_event",
                Args::new([conn.clone()])
                    .with("event", event.clone())
                    .with("thread_id", thread_id.clone()),
            )
            .await?;
        }
        if world.is_true(&member_id).await?
            && (ordered(
                world,
                &seen_through_seq,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_policy_watermarks(\n                   room_id, thread_id, member_id, seen_through_seq\n               ) VALUES (?, ?, ?, ?)\n               ON CONFLICT(room_id, thread_id, member_id) DO UPDATE SET\n                   seen_through_seq=MAX(hosted_room_policy_watermarks.seen_through_seq, excluded.seen_through_seq)"), Val::tuple([room_id.clone(), thread_id.clone(), member_id.clone(), seen_through_seq.clone()])])).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_apply_room_activity`
fn apply_room_activity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let event = locals.take("event");
        let payload = locals.take("payload");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &event, &text("room_id")).await?]),
                )
                .await?,
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_text",
                    Args::new([payload.clone(), text("thread_id")]),
                )
                .await?,
            ]),
        )
        .await?;
        let room_id = part_1;
        let thread_id = part_2;
        let discussion_event_id = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_text",
            Args::new([payload.clone(), text("discussion_event_id")]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_policy:_DELETE_ACTIVE_EVENTS_SQL").await?, Val::tuple([room_id.clone(), discussion_event_id.clone()])])).await?;
        world.call(&conn, "execute", Args::new([text("DELETE FROM hosted_room_policy_threads WHERE room_id=? AND thread_id=? AND discussion_event_id=?"), Val::tuple([room_id.clone(), thread_id.clone(), discussion_event_id.clone()])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_apply_continued`
fn apply_continued(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let event = locals.take("event");
        let payload = locals.take("payload");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &event, &text("room_id")).await?]),
                )
                .await?,
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_text",
                    Args::new([payload.clone(), text("discussion_event_id")]),
                )
                .await?,
            ]),
        )
        .await?;
        let room_id = part_1;
        let discussion_event_id = part_2;
        let source = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT ");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_policy:_ROOM_EVENT_COLUMNS").await?, ' ', "").await?;
shown_3.push_str(" FROM hosted_room_events WHERE room_id=? AND event_id=?");
Val::from(shown_3) }, Val::tuple([room_id.clone(), discussion_event_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if source.is_none()
            || (!equal(
                world,
                &item(world, &source, &text("kind")).await?,
                &text("message.user"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let source_event = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row",
            Args::new([source.clone()]),
        )
        .await?;
        let thread_id = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_text",
            Args::new([
                item(world, &source_event, &text("payload")).await?,
                text("thread_id"),
            ]),
        )
        .await?;
        if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM hosted_room_events WHERE room_id=? AND seq>? AND seq<=?\n            AND kind='message.user' AND json_extract(payload_json, '$.thread_id')=? LIMIT 1"), Val::tuple([room_id.clone(), call(world, "builtins:int", Args::new([item(world, &source_event, &text("seq")).await?])).await?, call(world, "builtins:int", Args::new([item(world, &event, &text("seq")).await?])).await?, thread_id.clone()])])).await?, "fetchone", Args::default()).await?).await? {
return Ok(Val::None);
}
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_policy_threads(\n               room_id, thread_id, discussion_event_id, latest_user_seq, completed\n           ) VALUES (?, ?, ?, ?, 0)\n           ON CONFLICT(room_id, thread_id) DO UPDATE SET\n               discussion_event_id=excluded.discussion_event_id,\n               latest_user_seq=excluded.latest_user_seq, completed=0"), Val::tuple([room_id.clone(), thread_id.clone(), discussion_event_id.clone(), call(world, "builtins:int", Args::new([item(world, &source_event, &text("seq")).await?])).await?])])).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_store_active_event",
            Args::new([conn.clone()])
                .with("event", source_event.clone())
                .with("thread_id", thread_id.clone())
                .with("discussion_event_id", discussion_event_id.clone()),
        )
        .await?;
        let mut each_4 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT ");
shown_6 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_policy:_ROOM_EVENT_COLUMNS").await?, ' ', "").await?;
shown_6.push_str(" FROM hosted_room_events\n            WHERE room_id=? AND seq>? AND seq<=? AND kind IN (");
shown_6 += &shown(world, &world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_policy:_REOPENED_KINDS").await?])).await?).await?])).await?, ' ', "").await?;
shown_6.push_str(")\n              AND json_extract(payload_json, '$.discussion_event_id')=? ORDER BY seq");
Val::from(shown_6) }, Val::tuple({ let mut all_7 = Vec::new();
all_7.push(room_id.clone());
all_7.push(call(world, "builtins:int", Args::new([item(world, &source_event, &text("seq")).await?])).await?);
all_7.push(call(world, "builtins:int", Args::new([item(world, &event, &text("seq")).await?])).await?);
all_7.extend(world.items(&world.look_up("persistence.sqlite.gateway.hosted_room_policy:_REOPENED_KINDS").await?).await?);
all_7.push(discussion_event_id.clone());
all_7 })])).await?, "fetchall", Args::default()).await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_policy:_store_active_event",
                Args::new([conn.clone()])
                    .with(
                        "event",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    )
                    .with("thread_id", thread_id.clone())
                    .with("discussion_event_id", discussion_event_id.clone()),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_apply_stop_requested`
fn apply_stop_requested(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let event = locals.take("event");
        world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_policy_cursors\n           SET stopped_through_seq=MAX(stopped_through_seq, ?) WHERE room_id=?"), Val::tuple([call(world, "builtins:int", Args::new([item(world, &event, &text("seq")).await?])).await?, call(world, "builtins:str", Args::new([item(world, &event, &text("room_id")).await?])).await?])])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_apply_event`
fn apply_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let event = locals.take("event");
        let handler = world
            .call(
                &world
                    .look_up("persistence.sqlite.gateway.hosted_room_policy:_APPLY_BY_KIND")
                    .await?,
                "get",
                Args::new([call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_text",
                    Args::new([event.clone(), text("kind")]),
                )
                .await?]),
            )
            .await?;
        if !handler.is_none() {
            let payload = world
                .call(&event, "get", Args::new([text("payload")]))
                .await?;
            world
                .call(
                    &handler,
                    "__call__",
                    Args::new([
                        conn.clone(),
                        event.clone(),
                        if world
                            .is_instance(
                                &payload,
                                &world
                                    .look_up(
                                        "persistence.sqlite.gateway.hosted_room_policy:Mapping",
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            payload.clone()
                        } else {
                            NewDict::default().done()
                        },
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_ensure_cursor_and_transcript`
fn ensure_cursor_and_transcript(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_require_room",
            Args::new([conn.clone(), room_id.clone()]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT OR IGNORE INTO hosted_room_policy_cursors(\n               room_id, through_seq, stopped_through_seq, updated_at\n           ) VALUES (?, 0, 0, 0)"), Val::tuple([room_id.clone()])])).await?;
        let mut cursor = call(world, "builtins:int", Args::new([item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT through_seq FROM hosted_room_policy_cursors WHERE room_id=?"), Val::tuple([room_id.clone()])])).await?, "fetchone", Args::default()).await?, &text("through_seq")).await?])).await?;
        let transcript_state = world.call(&world.call(&conn, "execute", Args::new([text("SELECT schema_version FROM hosted_room_policy_transcript_state WHERE room_id=?"), Val::tuple([room_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if transcript_state.is_none()
            || (ordered(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &transcript_state, &text("schema_version")).await?]),
                )
                .await?,
                &world
                    .look_up(
                        "persistence.sqlite.gateway.hosted_room_policy:_TRANSCRIPT_SCHEMA_VERSION",
                    )
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            let mut each_1 = Each::of(
                world,
                &Val::tuple([
                    text("hosted_room_policy_events"),
                    text("hosted_room_policy_threads"),
                    text("hosted_room_policy_watermarks"),
                    text("hosted_room_policy_transcript"),
                ]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let table = thing_2;
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_3 = String::new();
                                shown_3.push_str("DELETE FROM ");
                                shown_3 += &shown(world, &table, ' ', "").await?;
                                shown_3.push_str(" WHERE room_id=?");
                                Val::from(shown_3)
                            },
                            Val::tuple([room_id.clone()]),
                        ]),
                    )
                    .await?;
            }
            world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_policy_cursors SET through_seq=0, stopped_through_seq=0 WHERE room_id=?"), Val::tuple([room_id.clone()])])).await?;
            cursor = Val::Int(0);
            world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_policy_transcript_state(room_id, schema_version)\n               VALUES (?, ?)\n               ON CONFLICT(room_id) DO UPDATE SET schema_version=excluded.schema_version"), Val::tuple([room_id.clone(), world.look_up("persistence.sqlite.gateway.hosted_room_policy:_TRANSCRIPT_SCHEMA_VERSION").await?])])).await?;
        }
        Ok(cursor.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:_published_task_events`
fn published_task_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let task_id = locals.take("task_id");
        if !world.is_true(&task_id).await? {
            return Ok(list(vec![]));
        }
        let digest = world
            .call(&task_id, "removeprefix", Args::new([text("dtask:")]))
            .await?;
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM hosted_room_events\n           WHERE room_id=? AND event_id IN (?, ?) ORDER BY seq"), Val::tuple([room_id.clone(), { let mut shown_1 = String::new();
shown_1.push_str("dmessage:");
shown_1 += &shown(world, &digest, ' ', "").await?;
Val::from(shown_1) }, { let mut shown_2 = String::new();
shown_2.push_str("dterminal:");
shown_2 += &shown(world, &digest, ' ', "").await?;
Val::from(shown_2) }])])).await?, "fetchall", Args::default()).await?;
        let events = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let row = thing_5;
                all_3.push(
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row",
                        Args::new([row.clone()]),
                    )
                    .await?,
                );
            }
            all_3
        });
        if {
            let mut found_6 = false;
            let mut each_8 = Each::of(world, &events).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let event = thing_9;
                if !equal(
                    world,
                    &world
                        .call(
                            &item(world, &event, &text("payload")).await?,
                            "get",
                            Args::new([text("task_id")]),
                        )
                        .await?,
                    &task_id,
                )
                .await?
                {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:PolicyProjectionError",
                    Args::new([text("published task receipt identity changed")]),
                )
                .await?,
            )
            .await);
        }
        Ok(events.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.__init__`
fn sqlite_hosted_room_policy_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                    "persistence.sqlite.gateway.hosted_room_policy:HostedFiles",
                    Args::new([store.clone()]),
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
                    "persistence.sqlite.gateway.hosted_room_policy:HostedFiles",
                    Args::new([
                        store.clone(),
                        Val::tuple([world
                            .look_up("persistence.sqlite.gateway.hosted_room_policy:ROOMS_STEP")
                            .await?]),
                    ]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._prepare`
fn sqlite_hosted_room_policy_repository_prepare(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let max_active_events = locals.take("max_active_events");
        if world
            .is_instance(&max_active_events, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(&max_active_events, &world.name("builtins:int")?)
                .await?)
            || (ordered(
                world,
                &max_active_events,
                &Val::Int(1),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("max_active_events must be a positive integer")]),
                )
                .await?,
            )
            .await);
        }
        let budget = call(world, "builtins:min", Args::new([op(world, Op::Sub, &op(world, Op::Pow, &Val::Int(2), &Val::Int(63)).await?, &Val::Int(2)).await?, call(world, "builtins:max", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_policy:MAX_ACTIVE_POLICY_EVENTS").await?, max_active_events.clone()])).await?])).await?;
        let path = world
            .call(
                &world.get(&this, "_files").await?,
                "path",
                Args::new([placement.clone()]),
            )
            .await?;
        let scope_1 = world
            .look_up("persistence.sqlite.gateway.hosted_room_policy:_PREPARED_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let mut capacity = world.call(&world.look_up("persistence.sqlite.gateway.hosted_room_policy:_PREPARED").await?, "get", Args::new([call(world, "persistence.sqlite.gateway.hosted_room_policy:file_identity", Args::new([path.clone()])).await?])).await?;
if capacity.is_none() || (ordered(world, &capacity, &budget, std::cmp::Ordering::is_lt).await?) {
capacity = world.call(&world.get(&this, "_room_files").await?, "_hosted_write", Args::new([placement.clone(), call(world, "persistence.sqlite.gateway.hosted_room_policy:partial", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_policy:_initialize_schema").await?]).with("capacity", budget.clone())).await?]).with("immediate", Val::Bool(false))).await?;
let new_3 = capacity.clone();
put_item(world, &world.look_up("persistence.sqlite.gateway.hosted_room_policy:_PREPARED").await?, &call(world, "persistence.sqlite.gateway.hosted_room_policy:file_identity", Args::new([path.clone()])).await?, new_3).await?;
}
return Ok(Flow::Return(capacity.clone()));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync`
fn sqlite_hosted_room_policy_repository_sync(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let latest_seq = locals.take("latest_seq");
        let read_events_page = Shared::of(
            world
                .look_up("persistence.sqlite.gateway.hosted_rooms:read_events_page")
                .await?,
        );
        let cursor = world.closure("persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>._cursor", &[], sqlite_hosted_room_policy_repository_sync_cursor, vec![Param { name: "conn", kind: "", default: None }], &[("room_id", &room_id)]);
        let cursor_2 = Shared::of(
            world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_write",
                    Args::new([placement.clone(), cursor.clone()])
                        .with("immediate", Val::Bool(true)),
                )
                .await?,
        );
        if ordered(
            world,
            &cursor_2.get(),
            &latest_seq,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let bound = world.closure("persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>._bound", &[], sqlite_hosted_room_policy_repository_sync_bound, vec![Param { name: "conn", kind: "", default: None }], &[("cursor", &cursor_2), ("room_id", &room_id)]);
            world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_read",
                    Args::new([placement.clone(), bound.clone()]),
                )
                .await?;
        }
        let rows = Shared::of(Val::None);
        let next_cursor = Shared::of(Val::None);
        while ordered(
            world,
            &cursor_2.get(),
            &latest_seq,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let page = world.call(&world.get(&this, "_room_files").await?, "_hosted_read", Args::new([placement.clone(), world.closure("persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>.<lambda>", &[], sqlite_hosted_room_policy_repository_sync_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("cursor", &cursor_2), ("read_events_page", &read_events_page), ("room_id", &room_id)])])).await?;
            rows.set(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&page, "get", Args::new([text("events"), list(vec![])]))
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let event = thing_3;
                    if !(world
                        .is_instance(
                            &event,
                            &world
                                .look_up("persistence.sqlite.gateway.hosted_room_policy:Mapping")
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(event.clone());
                }
                all_1
            }));
            next_cursor.set(
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_4 = world
                            .call(&page, "get", Args::new([text("cursor")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            cursor_2.get()
                        }
                    }]),
                )
                .await?,
            );
            if !world.is_true(&rows.get()).await?
                || (ordered(
                    world,
                    &next_cursor.get(),
                    &cursor_2.get(),
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_policy:PolicyProjectionError",
                        Args::new([text("hosted room policy cursor did not advance")]),
                    )
                    .await?,
                )
                .await);
            }
            let apply = world.closure("persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>._apply", &[], sqlite_hosted_room_policy_repository_sync_apply, vec![Param { name: "conn", kind: "", default: None }], &[("cursor", &cursor_2), ("next_cursor", &next_cursor), ("room_id", &room_id), ("rows", &rows)]);
            let moved = world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_write",
                    Args::new([placement.clone(), apply.clone()])
                        .with("immediate", Val::Bool(true)),
                )
                .await?;
            cursor_2.set(if moved.is_none() {
                next_cursor.get()
            } else {
                moved.clone()
            });
        }
        Ok(cursor_2.get())
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>._cursor`
fn sqlite_hosted_room_policy_repository_sync_cursor(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.shared("room_id");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_ensure_cursor_and_transcript",
            Args::new([conn.clone(), room_id.get()]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>._bound`
fn sqlite_hosted_room_policy_repository_sync_bound(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let cursor = locals.shared("cursor");
        let room_id = locals.shared("room_id");
        let room = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT next_seq FROM hosted_rooms WHERE room_id=?"),
                            Val::tuple([room_id.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if room.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:RoomNotFoundError",
                    Args::new([text("hosted room not found")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &cursor.get(),
            &call(
                world,
                "builtins:int",
                Args::new([item(world, &room, &text("next_seq")).await?]),
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:PolicyProjectionError",
                    Args::new([text("room policy cursor is ahead of the durable log")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>.<lambda>`
fn sqlite_hosted_room_policy_repository_sync_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let cursor = locals.shared("cursor");
        let read_events_page = locals.shared("read_events_page");
        let room_id = locals.shared("room_id");
        Ok(world
            .call(
                &read_events_page.get(),
                "__call__",
                Args::new([conn.clone()])
                    .with("room_id", room_id.get())
                    .with("since_seq", cursor.get())
                    .with(
                        "limit",
                        world
                            .look_up("persistence.sqlite.gateway.hosted_room_policy:MAX_LOG_LIMIT")
                            .await?,
                    ),
            )
            .await?)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>._apply`
fn sqlite_hosted_room_policy_repository_sync_apply(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let cursor = locals.shared("cursor");
        let next_cursor = locals.shared("next_cursor");
        let room_id = locals.shared("room_id");
        let rows = locals.shared("rows");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_require_room",
            Args::new([conn.clone(), room_id.get()]),
        )
        .await?;
        let current = world.call(&world.call(&conn, "execute", Args::new([text("SELECT through_seq FROM hosted_room_policy_cursors WHERE room_id=?"), Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?;
        if current.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:PolicyProjectionError",
                    Args::new([text("room policy cursor disappeared during replay")]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
            world,
            &call(
                world,
                "builtins:int",
                Args::new([item(world, &current, &text("through_seq")).await?]),
            )
            .await?,
            &cursor.get(),
        )
        .await?
        {
            return call(
                world,
                "builtins:int",
                Args::new([item(world, &current, &text("through_seq")).await?]),
            )
            .await;
        }
        let mut each_1 = Each::of(world, &rows.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let event = thing_2;
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_policy:_apply_event",
                Args::new([conn.clone(), event.clone()]),
            )
            .await?;
        }
        call(world, "persistence.sqlite.gateway.hosted_room_policy:fenced_update", Args::new([conn.clone(), text("UPDATE hosted_room_policy_cursors SET through_seq=?, updated_at=? WHERE room_id=?"), Val::tuple([next_cursor.get(), call(world, "builtins:float", Args::new([{ let first_3 = world.call(&item(world, &rows.get(), &Val::Int(-1)).await?, "get", Args::new([text("created_at")])).await?;
if world.is_true(&first_3).await? { first_3 } else { Val::Int(0) } }])).await?, room_id.get()]), call(world, "persistence.sqlite.gateway.hosted_room_policy:PolicyProjectionError", Args::new([text("room policy cursor disappeared during replay")])).await?])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.snapshot`
fn sqlite_hosted_room_policy_repository_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let latest_seq = locals.take("latest_seq");
        let max_active_events = locals.take("max_active_events");
        let capacity = Shared::of(Val::None);
        let read = world.closure("persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.snapshot.<locals>._read", &[], sqlite_hosted_room_policy_repository_snapshot_read, vec![Param { name: "conn", kind: "", default: None }], &[("capacity", &capacity), ("room_id", &room_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            capacity.set(
                world
                    .call(
                        &this,
                        "_prepare",
                        Args::new([placement.clone(), max_active_events.clone()]),
                    )
                    .await?,
            );
            world
                .call(
                    &this,
                    "_sync",
                    Args::new([placement.clone()])
                        .with("room_id", room_id.get())
                        .with("latest_seq", latest_seq.clone()),
                )
                .await?;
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

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.snapshot.<locals>._read`
fn sqlite_hosted_room_policy_repository_snapshot_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let capacity = locals.shared("capacity");
        let room_id = locals.shared("room_id");
        let cursor = world.call(&world.call(&conn, "execute", Args::new([text("SELECT through_seq, stopped_through_seq FROM hosted_room_policy_cursors WHERE room_id=?"), Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?;
        if cursor.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:RoomNotFoundError",
                    Args::new([text("hosted room checkpoint not found")]),
                )
                .await?,
            )
            .await);
        }
        let through_seq = call(
            world,
            "builtins:int",
            Args::new([item(world, &cursor, &text("through_seq")).await?]),
        )
        .await?;
        let stopped_through_seq = call(
            world,
            "builtins:int",
            Args::new([item(world, &cursor, &text("stopped_through_seq")).await?]),
        )
        .await?;
        let thread = world.call(&world.call(&conn, "execute", Args::new([text("SELECT thread_id, discussion_event_id FROM hosted_room_policy_threads\n                   WHERE room_id=? AND completed=0 AND latest_user_seq>?\n                   ORDER BY latest_user_seq, thread_id LIMIT 1"), Val::tuple([room_id.get(), stopped_through_seq.clone()])])).await?, "fetchone", Args::default()).await?;
        if thread.is_none() {
            return call(
                world,
                "persistence.sqlite.gateway.hosted_room_policy:PolicySnapshot",
                Args::default()
                    .with("through_seq", through_seq.clone())
                    .with("stopped_through_seq", stopped_through_seq.clone())
                    .with("events", Val::tuple([]))
                    .with("watermarks", NewDict::default().done()),
            )
            .await;
        }
        let thread_id = call(
            world,
            "builtins:str",
            Args::new([item(world, &thread, &text("thread_id")).await?]),
        )
        .await?;
        let events = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_discussion_events",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("thread_id", thread_id.clone())
                .with(
                    "discussion_event_id",
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &thread, &text("discussion_event_id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "bound_error",
                    text("active room policy projection exceeded its bound"),
                )
                .with("max_active_events", capacity.get()),
        )
        .await?;
        let watermark_rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT member_id, seen_through_seq FROM hosted_room_policy_watermarks\n                   WHERE room_id=? AND thread_id=?"), Val::tuple([room_id.get(), thread_id.clone()])])).await?, "fetchall", Args::default()).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:PolicySnapshot",
            Args::default()
                .with("through_seq", through_seq.clone())
                .with("stopped_through_seq", stopped_through_seq.clone())
                .with(
                    "events",
                    call(world, "builtins:tuple", Args::new([events.clone()])).await?,
                )
                .with("watermarks", {
                    let new_1 = NewDict::default();
                    let mut each_2 = Each::of(world, &watermark_rows).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let row = thing_3;
                        new_1.put(
                            Val::tuple([
                                thread_id.clone(),
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([item(world, &row, &text("member_id")).await?]),
                                )
                                .await?,
                            ]),
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &row, &text("seen_through_seq")).await?]),
                            )
                            .await?,
                        );
                    }
                    new_1.done()
                }),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.publication_exists`
fn sqlite_hosted_room_policy_repository_publication_exists(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.take("room_id");
        let task_id = locals.take("task_id");
        let status = locals.take("status");
        let execution_generation = locals.take("execution_generation");
        let max_active_events = locals.take("max_active_events");
        let [part_2, part_3] = unpack(world, &if equal(world, &status, &text("deferred")).await? { Val::tuple([text("SELECT 1 FROM hosted_room_policy_publications\n                     WHERE room_id=? AND task_id=? AND kind=? AND execution_generation=?"), Val::tuple([room_id.clone(), task_id.clone(), { let mut shown_1 = String::new();
shown_1.push_str("turn.");
shown_1 += &shown(world, &status, ' ', "").await?;
Val::from(shown_1) }, execution_generation.clone()])]) } else { Val::tuple([text("SELECT 1 FROM hosted_room_policy_publications\n                     WHERE room_id=? AND task_id=? AND kind IN ('turn.settled', 'turn.failed', 'turn.cancelled')"), Val::tuple([room_id.clone(), task_id.clone()])]) }).await?;
        let sql = Shared::of(part_2);
        let params = Shared::of(part_3);
        let read = world.closure("persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.publication_exists.<locals>._read", &[], sqlite_hosted_room_policy_repository_publication_exists_read, vec![Param { name: "conn", kind: "", default: None }], &[("params", &params), ("sql", &sql)]);
        let scope_4 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            world
                .call(
                    &this,
                    "_prepare",
                    Args::new([placement.clone(), max_active_events.clone()]),
                )
                .await?;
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
        match leave(world, &scope_4, done_5).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.publication_exists.<locals>._read`
fn sqlite_hosted_room_policy_repository_publication_exists_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let params = locals.shared("params");
        let sql = locals.shared("sql");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .call(&conn, "execute", Args::new([sql.get(), params.get()]))
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.events_for_task`
fn sqlite_hosted_room_policy_repository_events_for_task(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let source_event_seq = locals.shared("source_event_seq");
        let input_context = locals.shared("input_context");
        let task_id = locals.shared("task_id");
        let max_active_events = locals.take("max_active_events");
        let capacity = Shared::of(Val::None);
        let read = world.closure("persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.events_for_task.<locals>._read", &[], sqlite_hosted_room_policy_repository_events_for_task_read, vec![Param { name: "conn", kind: "", default: None }], &[("capacity", &capacity), ("input_context", &input_context), ("room_id", &room_id), ("source_event_seq", &source_event_seq), ("task_id", &task_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            capacity.set(
                world
                    .call(
                        &this,
                        "_prepare",
                        Args::new([placement.clone(), max_active_events.clone()]),
                    )
                    .await?,
            );
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([world
                        .call(
                            &world.get(&this, "_files").await?,
                            "_hosted_read",
                            Args::new([placement.clone(), read.clone()]),
                        )
                        .await?]),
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

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.events_for_task.<locals>._read`
fn sqlite_hosted_room_policy_repository_events_for_task_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let capacity = locals.shared("capacity");
        let input_context = locals.shared("input_context");
        let room_id = locals.shared("room_id");
        let source_event_seq = locals.shared("source_event_seq");
        let task_id = locals.shared("task_id");
        let published = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_published_task_events",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("task_id", task_id.get()),
        )
        .await?;
        let mut events = Val::None;
        if !input_context.get().is_none() {
            let context = call(
                world,
                "persistence.sqlite.gateway.hosted_room_policy:validate_task_input",
                Args::new([input_context.get()]),
            )
            .await?;
            let seqs = call(
                world,
                "builtins:sorted",
                Args::new([set(world, {
                    let mut all_1 = Vec::new();
                    all_1.push(source_event_seq.get());
                    all_1.extend(
                        world
                            .items(&item(world, &context, &text("event_seqs")).await?)
                            .await?,
                    );
                    all_1
                })
                .await?]),
            )
            .await?;
            let placeholders = world
                .call(
                    &text(","),
                    "join",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &seqs).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let _unused = thing_4;
                            all_2.push(text("?"));
                        }
                        all_2
                    })]),
                )
                .await?;
            let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("SELECT * FROM hosted_room_events WHERE room_id=? AND seq IN (");
shown_5 += &shown(world, &placeholders, ' ', "").await?;
shown_5.push_str(") ORDER BY seq");
Val::from(shown_5) }, Val::tuple({ let mut all_6 = Vec::new();
all_6.push(room_id.get());
all_6.extend(world.items(&seqs).await?);
all_6 })])).await?, "fetchall", Args::default()).await?;
            if !equal(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &call(world, "builtins:len", Args::new([seqs.clone()])).await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_policy:PolicyProjectionError",
                        Args::new([text("admitted task input event is missing")]),
                    )
                    .await?,
                )
                .await);
            }
            events = {
                let new_7 = NewDict::default();
                let mut each_8 = Each::of(world, &rows).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let row_2 = thing_9;
                    new_7.put(
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row_2, &text("seq")).await?]),
                        )
                        .await?,
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row",
                            Args::new([row_2.clone()]),
                        )
                        .await?,
                    );
                }
                new_7.done()
            };
            let source_event = item(world, &events, &source_event_seq.get()).await?;
            let thread_id = call(
                world,
                "persistence.sqlite.gateway.hosted_room_policy:_text",
                Args::new([
                    item(world, &source_event, &text("payload")).await?,
                    text("thread_id"),
                ]),
            )
            .await?;
            if (!equal(
                world,
                &item(world, &source_event, &text("kind")).await?,
                &text("message.user"),
            )
            .await?)
                || !world.is_true(&thread_id).await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_policy:PolicyProjectionError",
                        Args::new([text("admitted task source is not a user discussion")]),
                    )
                    .await?,
                )
                .await);
            }
            let latest = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM hosted_room_events\n                    WHERE room_id=? AND kind='message.user' AND json_extract(payload_json, '$.thread_id')=?\n                    ORDER BY seq DESC LIMIT 1"), Val::tuple([room_id.get(), thread_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if !latest.is_none() {
                let new_10 = call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row",
                    Args::new([latest.clone()]),
                )
                .await?;
                put_item(
                    world,
                    &events,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &latest, &text("seq")).await?]),
                    )
                    .await?,
                    new_10,
                )
                .await?;
            }
            let mut each_11 = Each::of(world, &published).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let event = thing_12;
                let new_13 = event.clone();
                put_item(
                    world,
                    &events,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &event, &text("seq")).await?]),
                    )
                    .await?,
                    new_13,
                )
                .await?;
            }
            return call(
                world,
                "persistence.sqlite.gateway.hosted_room_policy:_with_historical_rosters",
                Args::new([
                    conn.clone(),
                    room_id.get(),
                    list({
                        let mut all_14 = Vec::new();
                        let mut each_15 = Each::of(
                            world,
                            &call(world, "builtins:sorted", Args::new([events.clone()])).await?,
                        )
                        .await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let seq = thing_16;
                            all_14.push(item(world, &events, &seq).await?);
                        }
                        all_14
                    }),
                ]),
            )
            .await;
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_17 = String::new();
shown_17.push_str("SELECT ");
shown_17 += &shown(world, &world.look_up("persistence.sqlite.gateway.hosted_room_policy:_ROOM_EVENT_COLUMNS").await?, ' ', "").await?;
shown_17.push_str(" FROM hosted_room_events WHERE room_id=? AND seq=?");
Val::from(shown_17) }, Val::tuple([room_id.get(), source_event_seq.get()])])).await?, "fetchone", Args::default()).await?;
        if row.is_none()
            || (!equal(
                world,
                &item(world, &row, &text("kind")).await?,
                &text("message.user"),
            )
            .await?)
        {
            return Ok(published.clone());
        }
        let source = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row",
            Args::new([row.clone()]),
        )
        .await?;
        events = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:_discussion_events",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with(
                    "thread_id",
                    call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_policy:_text",
                        Args::new([
                            item(world, &source, &text("payload")).await?,
                            text("thread_id"),
                        ]),
                    )
                    .await?,
                )
                .with(
                    "discussion_event_id",
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &source, &text("event_id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "bound_error",
                    text("task policy projection exceeded its bound"),
                )
                .with("max_active_events", capacity.get()),
        )
        .await?;
        let by_seq = {
            let new_18 = NewDict::default();
            let mut each_19 = Each::of(
                world,
                &Val::tuple({
                    let mut all_21 = Vec::new();
                    all_21.extend(world.items(&events).await?);
                    all_21.extend(world.items(&published).await?);
                    all_21
                }),
            )
            .await?;
            while let Some(thing_20) = each_19.next(world).await? {
                let event_2 = thing_20;
                new_18.put(item(world, &event_2, &text("seq")).await?, event_2.clone());
            }
            new_18.done()
        };
        let new_22 = source.clone();
        put_item(world, &by_seq, &source_event_seq.get(), new_22).await?;
        Ok(list({
            let mut all_23 = Vec::new();
            let mut each_24 = Each::of(
                world,
                &call(world, "builtins:sorted", Args::new([by_seq.clone()])).await?,
            )
            .await?;
            while let Some(thing_25) = each_24.next(world).await? {
                let seq = thing_25;
                all_23.push(item(world, &by_seq, &seq).await?);
            }
            all_23
        }))
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.compact_completed`
fn sqlite_hosted_room_policy_repository_compact_completed(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let max_active_events = locals.take("max_active_events");
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.compact_completed.<locals>._txn", &[], sqlite_hosted_room_policy_repository_compact_completed_txn, vec![Param { name: "conn", kind: "", default: None }], &[("room_id", &room_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_policy:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &this,
                    "_prepare",
                    Args::new([placement.clone(), max_active_events.clone()]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_write",
                    Args::new([placement.clone(), txn.clone()]).with("immediate", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.compact_completed.<locals>._txn`
fn sqlite_hosted_room_policy_repository_compact_completed_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.shared("room_id");
        let mut each_1 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT discussion_event_id FROM hosted_room_policy_threads WHERE room_id=? AND completed=1"), Val::tuple([room_id.get()])])).await?, "fetchall", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.gateway.hosted_room_policy:_DELETE_ACTIVE_EVENTS_SQL").await?, Val::tuple([room_id.get(), call(world, "builtins:str", Args::new([item(world, &row, &text("discussion_event_id")).await?])).await?])])).await?;
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM hosted_room_policy_threads WHERE room_id=? AND completed=1"),
                    Val::tuple([room_id.get()]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_initialize_schema",
        initialize_schema
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_event_from_room_row",
        event_from_room_row
    ),
    code!("persistence.sqlite.gateway.hosted_room_policy:_text", text_),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_require_room",
        require_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_settled_message",
        settled_message
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_settled_source_users",
        settled_source_users
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_store_active_event",
        store_active_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_store_transcript_event",
        store_transcript_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_with_historical_rosters",
        with_historical_rosters
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_discussion_events",
        discussion_events
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_apply_user_message",
        apply_user_message
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_apply_discussion_event",
        apply_discussion_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_apply_room_activity",
        apply_room_activity
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_apply_continued",
        apply_continued
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_apply_stop_requested",
        apply_stop_requested
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_apply_event",
        apply_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_ensure_cursor_and_transcript",
        ensure_cursor_and_transcript
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:_published_task_events",
        published_task_events
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.__init__",
        sqlite_hosted_room_policy_repository_init
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._prepare",
        sqlite_hosted_room_policy_repository_prepare
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync",
        sqlite_hosted_room_policy_repository_sync
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>._cursor",
        sqlite_hosted_room_policy_repository_sync_cursor
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>._bound",
        sqlite_hosted_room_policy_repository_sync_bound
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>.<lambda>",
        sqlite_hosted_room_policy_repository_sync_lambda
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository._sync.<locals>._apply",
        sqlite_hosted_room_policy_repository_sync_apply
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.snapshot",
        sqlite_hosted_room_policy_repository_snapshot
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.snapshot.<locals>._read",
        sqlite_hosted_room_policy_repository_snapshot_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.publication_exists",
        sqlite_hosted_room_policy_repository_publication_exists
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.publication_exists.<locals>._read",
        sqlite_hosted_room_policy_repository_publication_exists_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.events_for_task",
        sqlite_hosted_room_policy_repository_events_for_task
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.events_for_task.<locals>._read",
        sqlite_hosted_room_policy_repository_events_for_task_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.compact_completed",
        sqlite_hosted_room_policy_repository_compact_completed
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_policy:SQLiteHostedRoomPolicyRepository.compact_completed.<locals>._txn",
        sqlite_hosted_room_policy_repository_compact_completed_txn
    ),
];
