//! `persistence.sqlite.conversation._store.reply_delivery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.reply_delivery:settle_reply_visibility`
fn settle_reply_visibility(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let message_id = locals.shared("message_id");
        let turn_id = locals.shared("turn_id");
        let hidden = locals.shared("hidden");
        let do_ = world.closure("persistence.sqlite.conversation._store.reply_delivery:settle_reply_visibility.<locals>._do", &[], settle_reply_visibility_do, vec![Param { name: "conn", kind: "", default: None }], &[("hidden", &hidden), ("message_id", &message_id), ("session_id", &session_id), ("turn_id", &turn_id)]);
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.reply_delivery:settle_reply_visibility.<locals>._do`
fn settle_reply_visibility_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let hidden = locals.shared("hidden");
        let message_id = locals.shared("message_id");
        let session_id = locals.shared("session_id");
        let turn_id = locals.shared("turn_id");
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, display_metadata, display_kind FROM messages WHERE session_id = ? AND role = 'assistant' AND (active = 1 OR compacted = 1) AND (? IS NULL OR id = ?) AND json_valid(display_metadata) AND (json_extract(display_metadata, '$.pending_silence_turn') = ? OR json_extract(display_metadata, '$.settled_silence_turn') = ?)"), Val::tuple([session_id.get(), message_id.get(), message_id.get(), turn_id.get(), turn_id.get()])])).await?, "fetchall", Args::default()).await?;
        if !world.is_true(&rows).await? || !world.is_true(&turn_id.get()).await? {
            return Ok(Val::Bool(false));
        }
        let kind = if world.is_true(&hidden.get()).await? {
            text("hidden")
        } else {
            Val::None
        };
        let mut row = Val::None;
        let mut metadata = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            row = thing_2;
            metadata = {
                let first_3 = call(world, "persistence.sqlite.conversation._store.reply_delivery:_decode_display_metadata", Args::new([item(world, &row, &Val::Int(1)).await?])).await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    NewDict::default().done()
                }
            };
            if !equal(
                world,
                &world
                    .call(&metadata, "get", Args::new([text("pending_silence_turn")]))
                    .await?,
                &turn_id.get(),
            )
            .await?
            {
                if (!equal(
                    world,
                    &world
                        .call(&metadata, "get", Args::new([text("settled_silence_turn")]))
                        .await?,
                    &turn_id.get(),
                )
                .await?)
                    || (!equal(world, &item(world, &row, &Val::Int(2)).await?, &kind).await?)
                {
                    return Ok(Val::Bool(false));
                }
            } else if !equal(
                world,
                &item(world, &row, &Val::Int(2)).await?,
                &text("hidden"),
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
        }
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            row = thing_5;
            metadata = {
                let first_6 = call(world, "persistence.sqlite.conversation._store.reply_delivery:_decode_display_metadata", Args::new([item(world, &row, &Val::Int(1)).await?])).await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    NewDict::default().done()
                }
            };
            world
                .call(
                    &metadata,
                    "pop",
                    Args::new([text("pending_silence_turn"), Val::None]),
                )
                .await?;
            put_item(
                world,
                &metadata,
                &text("settled_silence_turn"),
                turn_id.get(),
            )
            .await?;
            world.call(&conn, "execute", Args::new([text("UPDATE messages SET display_kind = ?, display_metadata = ? WHERE id = ? AND session_id = ?"), Val::tuple([kind.clone(), call(world, "persistence.sqlite.conversation._store.reply_delivery:_encode_display_metadata", Args::new([metadata.clone()])).await?, item(world, &row, &Val::Int(0)).await?, session_id.get()])])).await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.conversation._store.reply_delivery:pending_reply_holds`
fn pending_reply_holds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT DISTINCT json_extract(display_metadata, '$.pending_silence_turn'), json_extract(display_metadata, '$.silence_admission_id') FROM messages WHERE session_id=? AND role='assistant' AND display_kind='hidden' AND (active=1 OR compacted=1) AND json_valid(display_metadata) AND json_type(display_metadata, '$.pending_silence_turn')='text' AND json_type(display_metadata, '$.silence_admission_id')='text'"), Val::tuple([session_id.clone()])])).await?, "fetchall", Args::default()).await?;
return Ok(Flow::Return(call(world, "builtins:tuple", Args::new([list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &rows).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
all_4.push(Val::tuple([item(world, &row, &Val::Int(0)).await?, item(world, &row, &Val::Int(1)).await?]));
}
all_4 })])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.reply_delivery:repair_reply_hold`
fn repair_reply_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let target_row = locals.take("target_row");
        let serialized = locals.take("serialized");
        let incoming = {
            let first_1 = call(
                world,
                "persistence.sqlite.conversation._store.reply_delivery:_decode_display_metadata",
                Args::new([item(world, &serialized, &text("display_metadata")).await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let original = {
            let first_2 = call(
                world,
                "persistence.sqlite.conversation._store.reply_delivery:_decode_display_metadata",
                Args::new([item(world, &target_row, &text("display_metadata")).await?]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        };
        if !(world
            .is_true(
                &world
                    .call(&incoming, "get", Args::new([text("pending_silence_turn")]))
                    .await?,
            )
            .await?
            || world
                .is_true(
                    &world
                        .call(&original, "get", Args::new([text("pending_silence_turn")]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let message_id = call(
            world,
            "builtins:int",
            Args::new([item(world, &target_row, &text("id")).await?]),
        )
        .await?;
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT display_kind, display_metadata FROM messages WHERE id=? AND session_id=?"), Val::tuple([message_id.clone(), session_id.clone()])])).await?, "fetchone", Args::default()).await?;
        let metadata = {
            let first_3 = call(
                world,
                "persistence.sqlite.conversation._store.reply_delivery:_decode_display_metadata",
                Args::new([item(world, &row, &Val::Int(1)).await?]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                NewDict::default().done()
            }
        };
        if world
            .is_true(
                &world
                    .call(&incoming, "get", Args::new([text("pending_silence_turn")]))
                    .await?,
            )
            .await?
            && (item(world, &row, &Val::Int(0)).await?.is_none())
        {
            world
                .call(
                    &metadata,
                    "update",
                    Args::new([{
                        let new_4 = NewDict::default();
                        let mut each_5 = Each::of(
                            world,
                            &Val::tuple([
                                text("pending_silence_turn"),
                                text("silence_admission_id"),
                            ]),
                        )
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let key = thing_6;
                            if !(contains(world, &incoming, &key).await?) {
                                continue;
                            }
                            new_4.put(key.clone(), item(world, &incoming, &key).await?);
                        }
                        new_4.done()
                    }]),
                )
                .await?;
        } else if world
            .is_true(
                &world
                    .call(&metadata, "get", Args::new([text("pending_silence_turn")]))
                    .await?,
            )
            .await?
            && (equal(
                world,
                &item(world, &serialized, &text("display_kind")).await?,
                &text("hidden"),
            )
            .await?)
            && !(world
                .is_true(
                    &world
                        .call(&incoming, "get", Args::new([text("pending_silence_turn")]))
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &metadata,
                    "pop",
                    Args::new([text("pending_silence_turn"), Val::None]),
                )
                .await?;
            world
                .call(
                    &metadata,
                    "pop",
                    Args::new([text("silence_admission_id"), Val::None]),
                )
                .await?;
        } else {
            return Ok(Val::None);
        }
        world.call(&conn, "execute", Args::new([text("UPDATE messages SET display_kind=?, display_metadata=? WHERE id=? AND session_id=?"), Val::tuple([text("hidden"), call(world, "persistence.sqlite.conversation._store.reply_delivery:_encode_display_metadata", Args::new([metadata.clone()])).await?, message_id.clone(), session_id.clone()])])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.reply_delivery:settle_reply_visibility",
        settle_reply_visibility
    ),
    code!(
        "persistence.sqlite.conversation._store.reply_delivery:settle_reply_visibility.<locals>._do",
        settle_reply_visibility_do
    ),
    code!(
        "persistence.sqlite.conversation._store.reply_delivery:pending_reply_holds",
        pending_reply_holds
    ),
    code!(
        "persistence.sqlite.conversation._store.reply_delivery:repair_reply_hold",
        repair_reply_hold
    ),
];
