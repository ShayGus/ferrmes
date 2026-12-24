//! `persistence.sqlite.conversation._store.mutation_transcript` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.mutation_transcript:rewind_in_transaction`
fn rewind_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let target_message_id = locals.take("target_message_id");
        let preserve_compaction_handoff = locals.take("preserve_compaction_handoff");
        let expected_active_ids = locals.take("expected_active_ids");
        let expected_target_content = locals.take("expected_target_content");
        call(world, "persistence.sqlite.conversation._store.mutation_transcript:_check_transcript_write_guards", Args::new([holder.clone(), conn.clone(), session_id.clone(), Val::None]).with("reject_active_turn_lease", Val::Bool(true)).with("reject_active_compression_lock", Val::Bool(true))).await?;
        if !expected_active_ids.is_none() {
            let active_rows = world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.conversation._store.mutation_transcript:_ACTIVE_IDS_SQL").await?, Val::tuple([session_id.clone()])])).await?, "fetchall", Args::default()).await?;
            if !equal(
                world,
                &list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &active_rows).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let r = thing_3;
                        all_1.push(
                            call(
                                world,
                                "builtins:int",
                                Args::new([item(world, &r, &Val::Int(0)).await?]),
                            )
                            .await?,
                        );
                    }
                    all_1
                }),
                &expected_active_ids,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text(
                            "active transcript changed before the rewind could be persisted",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM messages WHERE id = ? AND session_id = ?"),
                            Val::tuple([target_message_id.clone(), session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("message ");
                        shown_4 += &shown(world, &target_message_id, ' ', "").await?;
                        shown_4.push_str(" not found in session ");
                        shown_4 += &shown(world, &session_id, ' ', "").await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let target_row = call(world, "builtins:dict", Args::new([row.clone()])).await?;
        if !equal(
            world,
            &world
                .call(&target_row, "get", Args::new([text("role")]))
                .await?,
            &text("user"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("rewind target must be a 'user' message (got role=");
                        shown_5 += &shown(
                            world,
                            &world
                                .call(&target_row, "get", Args::new([text("role")]))
                                .await?,
                            'r',
                            "",
                        )
                        .await?;
                        shown_5.push_str(", id=");
                        shown_5 += &shown(world, &target_message_id, ' ', "").await?;
                        shown_5.push_str(")");
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let value_6 = Val::None;
        let mut replacement_message_id = value_6.clone();
        let mut replacement = value_6.clone();
        if world.is_true(&preserve_compaction_handoff).await? || !expected_target_content.is_none()
        {
            replacement = call(
                world,
                "persistence.sqlite.conversation._store.mutation_transcript:_split_rewind_target",
                Args::new([
                    holder.clone(),
                    target_row.clone(),
                    expected_target_content.clone(),
                    preserve_compaction_handoff.clone(),
                ]),
            )
            .await?;
        }
        let ids = list({
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT id FROM messages WHERE session_id = ? AND id >= ? AND active = 1"), Val::tuple([session_id.clone(), target_message_id.clone()])])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let r = thing_9;
                all_7.push(item(world, &r, &Val::Int(0)).await?);
            }
            all_7
        });
        if world.is_true(&ids).await? {
            let links = call(
                world,
                "persistence.sqlite.conversation._store.mutation_transcript:snapshot_display_links",
                Args::new([conn.clone(), session_id.clone()]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([text("UPDATE messages SET compacted = 0 WHERE session_id = ? AND active = 0 AND compacted = 1 AND display_kind = ? AND display_order > id AND display_order IN (SELECT id FROM messages WHERE session_id = ? AND active = 1 AND display_kind = ? AND id >= ?)"), Val::tuple([session_id.clone(), world.look_up("persistence.sqlite.conversation._store.mutation_transcript:STEER_DISPLAY_KIND").await?, session_id.clone(), world.look_up("persistence.sqlite.conversation._store.mutation_transcript:STEER_DISPLAY_KIND").await?, target_message_id.clone()])])).await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("UPDATE messages SET active = 0 WHERE id IN (");
shown_10 += &shown(world, &call(world, "persistence.sqlite.conversation._store.mutation_transcript:_placeholders", Args::new([ids.clone()])).await?, ' ', "").await?;
shown_10.push_str(")");
Val::from(shown_10) }, ids.clone()])).await?;
            let mut each_11 = Each::of(world, &ids).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let row_id = thing_12;
                world
                    .call(&links, "pop", Args::new([row_id.clone(), Val::None]))
                    .await?;
            }
            call(world, "persistence.sqlite.conversation._store.mutation_transcript:link_legacy_display_copies", Args::new([conn.clone(), session_id.clone(), Val::tuple([links.clone(), list(vec![])])])).await?;
        }
        if !replacement.is_none() {
            call(
                world,
                "persistence.sqlite.conversation._store.mutation_transcript:_insert_message_rows",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    list(vec![replacement.clone()]),
                ]),
            )
            .await?;
            replacement_message_id = call(
                world,
                "builtins:int",
                Args::new([item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text("SELECT last_insert_rowid()")]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?]),
            )
            .await?;
        }
        world.call(&conn, "execute", Args::new([text("UPDATE sessions SET rewind_count = COALESCE(rewind_count, 0) + 1 WHERE id = ?"), Val::tuple([session_id.clone()])])).await?;
        let [part_13, part_14] = unpack(world, &call(world, "persistence.sqlite.conversation._store.mutation_transcript:_active_transcript_counts", Args::new([conn.clone(), session_id.clone()])).await?).await?;
        let message_count = part_13;
        let tool_call_count = part_14;
        world.call(&conn, "execute", Args::new([{ let mut shown_15 = String::new();
shown_15 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.mutation_transcript:_SET_COUNTERS_SQL").await?, ' ', "").await?;
shown_15.push_str(" WHERE id = ?");
Val::from(shown_15) }, Val::tuple([message_count.clone(), tool_call_count.clone(), session_id.clone()])])).await?;
        let head_id = item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT MAX(id) FROM messages WHERE session_id = ? AND active = 1"), Val::tuple([session_id.clone()])])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?;
        Ok(Val::tuple([
            target_row.clone(),
            ids.clone(),
            head_id.clone(),
            replacement_message_id.clone(),
        ]))
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.conversation._store.mutation_transcript:rewind_in_transaction",
    rewind_in_transaction
)];
