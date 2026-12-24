//! `persistence.sqlite.gateway._local_lineage` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway._local_lineage:moved_receipts`
fn moved_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let target_ids = locals.take("target_ids");
        let target = text(
            "CAST(CASE WHEN json_valid(m.value) THEN json_extract(m.value, '$.entry.session_id') END AS TEXT)",
        );
        let params = list(vec![
            op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .look_up("persistence.sqlite.gateway._local_lineage:POLICY_PREFIX")
                        .await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?,
        ]);
        let mut rows = text("state_meta m JOIN sessions s");
        if !target_ids.is_none() {
            if !world.is_true(&target_ids).await? {
                return Ok(NewDict::default().done());
            }
            rows = {
                let mut shown_1 = String::new();
                shown_1.push_str("json_each(?) AS wanted CROSS JOIN state_meta m INDEXED BY idx_state_meta_local_target ON ");
                shown_1 += &shown(world, &target, ' ', "").await?;
                shown_1.push_str(" = wanted.value AND wanted.type = 'text' CROSS JOIN sessions s");
                Val::from(shown_1)
            };
            world
                .call(
                    &params,
                    "append",
                    Args::new([call(
                        world,
                        "json:dumps",
                        Args::new([
                            call(world, "builtins:list", Args::new([target_ids.clone()])).await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        let query = {
            let mut shown_2 = String::new();
            shown_2.push_str("SELECT substr(m.key, ?), s.id, s.source FROM ");
            shown_2 += &shown(world, &rows, ' ', "").await?;
            shown_2.push_str(" ON s.id = ");
            shown_2 += &shown(world, &target, ' ', "").await?;
            shown_2.push_str(" WHERE m.key GLOB '");
            shown_2 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.gateway._local_lineage:POLICY_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("*' AND s.session_key IS NOT NULL AND s.session_key IS NOT CASE WHEN json_valid(m.value) THEN json_extract(m.value, '$.route') END");
            Val::from(shown_2)
        };
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(&conn, "execute", Args::new([query.clone(), params.clone()]))
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7, part_8] = unpack(world, &thing_5).await?;
                let owner = part_6;
                let row_id = part_7;
                let source = part_8;
                new_3.put(owner.clone(), Val::tuple([row_id.clone(), source.clone()]));
            }
            new_3.done()
        })
    })
}

/// `persistence.sqlite.gateway._local_lineage:release_receipts`
fn release_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let owners = locals.take("owners");
        world.call(&conn, "executemany", Args::new([text("DELETE FROM state_meta WHERE key IN (?,?)"), list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &owners).await?;
while let Some(thing_3) = each_2.next(world).await? {
let owner = thing_3;
all_1.push(Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.gateway._local_lineage:POLICY_PREFIX").await?, &owner).await?, op(world, Op::Add, &world.look_up("persistence.sqlite.gateway._local_lineage:LEGACY_PREFIX").await?, &owner).await?]));
}
all_1 })])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway._local_lineage:hand_off_conversations`
fn hand_off_conversations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let moved = locals.take("moved");
        let handed = NewDict::default().done();
        let mut each_1 =
            Each::of(world, &world.call(&moved, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let owner = part_3;
            let [part_5, part_6] = unpack(world, &part_4).await?;
            let target = part_5;
            let source = part_6;
            let saved = world.call(&world.call(&conn, "execute", Args::new([text("SELECT value FROM state_meta WHERE key=?"), Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.gateway._local_lineage:POLICY_PREFIX").await?, &owner).await?])])).await?, "fetchone", Args::default()).await?;
            let lineage = if world.is_true(&saved).await? {
                world
                    .call(
                        &{
                            let first_7 = call(
                                world,
                                "persistence.sqlite.gateway._local_lineage:_receipt",
                                Args::new([item(world, &saved, &Val::Int(0)).await?]),
                            )
                            .await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("lineage"), list(vec![owner.clone()])]),
                    )
                    .await?
            } else {
                list(vec![owner.clone()])
            };
            if !(world
                .is_instance(&lineage, &world.name("builtins:list")?)
                .await?)
                || !({
                    let mut found_8 = true;
                    let mut each_10 = Each::of(world, &lineage).await?;
                    'search_9: while let Some(thing_11) = each_10.next(world).await? {
                        let sid = thing_11;
                        if !(world
                            .is_instance(&sid, &world.name("builtins:str")?)
                            .await?)
                        {
                            found_8 = false;
                            break 'search_9;
                        }
                    }
                    found_8
                })
            {
                continue;
            }
            let segments = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([list({
                            let mut all_12 = Vec::new();
                            all_12.push(owner.clone());
                            all_12.extend(world.items(&lineage).await?);
                            all_12
                        })]),
                    )
                    .await?]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("UPDATE sessions SET (");
shown_13 += &shown(world, &world.look_up("persistence.sqlite.gateway._local_lineage:_LANE_IDENTITY").await?, ' ', "").await?;
shown_13.push_str(") = (SELECT ");
shown_13 += &shown(world, &world.look_up("persistence.sqlite.gateway._local_lineage:_LANE_IDENTITY").await?, ' ', "").await?;
shown_13.push_str(" FROM sessions WHERE id=?) WHERE id IN (SELECT value FROM json_each(?)) AND id != ?");
Val::from(shown_13) }, Val::tuple([target.clone(), call(world, "json:dumps", Args::new([segments.clone()])).await?, target.clone()])])).await?;
            call(
                world,
                "persistence.sqlite.gateway._local_lineage:_title_follows_head",
                Args::new([
                    conn.clone(),
                    owner.clone(),
                    call(
                        world,
                        "persistence.sqlite.gateway._local_lineage:_segment_root",
                        Args::new([conn.clone(), segments.clone(), target.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
            put_item(
                world,
                &handed,
                &owner,
                Val::tuple([target.clone(), source.clone()]),
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.gateway._local_lineage:release_receipts",
            Args::new([conn.clone(), handed.clone()]),
        )
        .await?;
        Ok(handed.clone())
    })
}

/// `persistence.sqlite.gateway._local_lineage:_receipt`
fn receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.gateway._local_lineage:_segment_root`
fn segment_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let segments = locals.take("segments");
        let target = locals.take("target");
        if !contains(world, &segments, &target).await? {
            return Ok(target.clone());
        }
        let mut index = world
            .call(&segments, "index", Args::new([target.clone()]))
            .await?;
        let mut row = Val::None;
        while (ordered(world, &index, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && world
                .is_true(&{
                    row = world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT end_reason FROM sessions WHERE id=?"),
                                        Val::tuple([item(
                                            world,
                                            &segments,
                                            &op(world, Op::Sub, &index, &Val::Int(1)).await?,
                                        )
                                        .await?]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?;
                    row.clone()
                })
                .await?
            && (equal(
                world,
                &item(world, &row, &Val::Int(0)).await?,
                &text("compression"),
            )
            .await?)
        {
            index = change(world, Op::Sub, &index, &Val::Int(1)).await?;
        }
        item(world, &segments, &index).await
    })
}

/// `persistence.sqlite.gateway._local_lineage:_title_follows_head`
fn title_follows_head(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let owner = locals.take("owner");
        let head = locals.take("head");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT title, title_source, hidden FROM sessions WHERE id=?"),
                            Val::tuple([owner.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if (equal(world, &head, &owner).await?)
            || row.is_none()
            || !(world
                .is_true(&item(world, &row, &Val::Int(0)).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let kept = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT title, title_source FROM sessions WHERE id=?"),
                            Val::tuple([head.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if kept.is_none()
            || (world
                .is_true(&item(world, &kept, &Val::Int(0)).await?)
                .await?
                && (ordered(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway._local_lineage:_title_rank",
                        Args::new([item(world, &kept, &Val::Int(1)).await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "persistence.sqlite.gateway._local_lineage:_title_rank",
                        Args::new([item(world, &row, &Val::Int(1)).await?]),
                    )
                    .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?))
        {
            return Ok(Val::None);
        }
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET title=NULL WHERE id IN (?,?)"),
                    Val::tuple([owner.clone(), head.clone()]),
                ]),
            )
            .await?;
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("UPDATE sessions SET title=?, title_source=?, hidden=? WHERE id=?"),
                    Val::tuple({
                        let mut all_1 = Vec::new();
                        all_1.extend(world.items(&row).await?);
                        all_1.push(head.clone());
                        all_1
                    }),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway._local_lineage:moved_receipts",
        moved_receipts
    ),
    code!(
        "persistence.sqlite.gateway._local_lineage:release_receipts",
        release_receipts
    ),
    code!(
        "persistence.sqlite.gateway._local_lineage:hand_off_conversations",
        hand_off_conversations
    ),
    code!(
        "persistence.sqlite.gateway._local_lineage:_receipt",
        receipt
    ),
    code!(
        "persistence.sqlite.gateway._local_lineage:_segment_root",
        segment_root
    ),
    code!(
        "persistence.sqlite.gateway._local_lineage:_title_follows_head",
        title_follows_head
    ),
];
