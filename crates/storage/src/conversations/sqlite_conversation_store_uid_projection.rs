//! `persistence.sqlite.conversation._store.uid_projection` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.uid_projection:Group.add`
fn group_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let row_id = locals.take("row_id");
        let ts = locals.take("ts");
        let active = locals.take("active");
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "count").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "count", new).await?;
        world
            .set(
                &this,
                "first_id",
                call(
                    world,
                    "builtins:min",
                    Args::new([world.get(&this, "first_id").await?, row_id.clone()]),
                )
                .await?,
            )
            .await?;
        if !ts.is_none()
            && ((world.get(&this, "min_ts").await?.is_none())
                || (ordered(
                    world,
                    &ts,
                    &world.get(&this, "min_ts").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?))
        {
            world.set(&this, "min_ts", ts.clone()).await?;
        }
        if world.is_true(&active).await? {
            world
                .call(
                    &world.get(&this, "live_ids").await?,
                    "add",
                    Args::new([row_id.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:choose`
fn choose(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let group = locals.take("group");
        let row_id = locals.take("row_id");
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&group, "live_ids").await?]),
            )
            .await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::tuple([
                Val::Bool(contains(world, &world.get(&group, "live_ids").await?, &row_id).await?),
                row_id.clone(),
            ]));
        }
        if !equal(world, &row_id, &world.get(&group, "first_id").await?).await? {
            return Ok(Val::tuple([Val::Bool(false), Val::None]));
        }
        let shown_ = call(
            world,
            "builtins:next",
            Args::new([
                call(
                    world,
                    "builtins:iter",
                    Args::new([world.get(&group, "live_ids").await?]),
                )
                .await?,
                world.get(&group, "first_id").await?,
            ]),
        )
        .await?;
        Ok(Val::tuple([Val::Bool(true), shown_.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:_is_model_only`
fn is_model_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut metadata = locals.take("metadata");
        if world
            .is_instance(&metadata, &world.name("builtins:str")?)
            .await?
        {
            let mut done_1 = block(async {
                metadata = call(world, "json:loads", Args::new([metadata.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        Ok({
            let first_3 = Val::Bool(
                world
                    .is_instance(&metadata, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_3).await? {
                call(world, "builtins:bool", Args::new([world.call(&metadata, "get", Args::new([world.look_up("persistence.sqlite.conversation._store.uid_projection:MODEL_ONLY_DISPLAY_METADATA_KEY").await?])).await?])).await?
            } else {
                first_3
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:is_occurrence`
fn is_occurrence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let keys = world.call(&row, "keys", Args::default()).await?;
        if !(world
            .is_true(&item(world, &row, &text("active")).await?)
            .await?
            || ((contains(world, &keys, &text("compacted")).await?)
                && world
                    .is_true(&item(world, &row, &text("compacted")).await?)
                    .await?))
        {
            return Ok(Val::Bool(false));
        }
        let uid = if contains(world, &keys, &text("message_uid")).await? {
            item(world, &row, &text("message_uid")).await?
        } else {
            Val::None
        };
        if !world.is_true(&uid).await?
            || world
                .is_true(&item(world, &row, &text("_compressed_summary")).await?)
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &row, &text("display_metadata")).await?,
                item(world, &row, &text("content")).await?,
            ]),
        )
        .await?;
        let metadata = part_1;
        let content = part_2;
        if world.is_true(&call(world, "persistence.sqlite.conversation._store.uid_projection:_is_model_only", Args::new([metadata.clone()])).await?).await? || (world.is_instance(&metadata, &world.name("builtins:str")?).await? && (contains(world, &metadata, &world.look_up("persistence.sqlite.conversation._store.uid_projection:INFLIGHT_TASK_RESTATEMENT").await?).await?)) {
return Ok(Val::Bool(false));
}
        Ok(Val::Bool(!(world.is_instance(&content, &world.name("builtins:str")?).await? && (contains(world, &item(world, &content, &slice(world, Val::None, world.look_up("persistence.sqlite.conversation._store.uid_projection:_FRAME_SCAN").await?, Val::None).await?).await?, &world.look_up("persistence.sqlite.conversation._store.uid_projection:_FRAME_LEAD").await?).await?))))
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:UidGroups.__init__`
fn uid_groups_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let rows = locals.take("rows");
        let skip = locals.take("skip");
        let skipped = call(world, "builtins:set", Args::new([skip.clone()])).await?;
        world
            .set(&this, "groups", NewDict::default().done())
            .await?;
        world.set(&this, "by_id", NewDict::default().done()).await?;
        world.set(&this, "slots", NewDict::default().done()).await?;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            if (contains(world, &skipped, &item(world, &row, &text("id")).await?).await?)
                || !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.uid_projection:is_occurrence",
                            Args::new([row.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                continue;
            }
            let key = world.call(&this, "key", Args::new([row.clone()])).await?;
            let mut group = world
                .call(
                    &world.get(&this, "groups").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if group.is_none() {
                let value_3 = call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:Group",
                    Args::default().with("first_id", item(world, &row, &text("id")).await?),
                )
                .await?;
                group = value_3.clone();
                let new_4 = value_3.clone();
                put_item(world, &world.get(&this, "groups").await?, &key, new_4).await?;
            }
            world
                .call(
                    &group,
                    "add",
                    Args::new([
                        item(world, &row, &text("id")).await?,
                        item(world, &row, &text("timestamp")).await?,
                        call(
                            world,
                            "builtins:bool",
                            Args::new([item(world, &row, &text("active")).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        world
            .set(
                &this,
                "lineage",
                Val::Bool(
                    ordered(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([set(world, {
                                let mut all_5 = Vec::new();
                                let mut each_6 =
                                    Each::of(world, &world.get(&this, "groups").await?).await?;
                                while let Some(thing_7) = each_6.next(world).await? {
                                    let [part_8, part_9] = unpack(world, &thing_7).await?;
                                    let sid = part_8;
                                    let _uid = part_9;
                                    all_5.push(sid.clone());
                                }
                                all_5
                            })
                            .await?]),
                        )
                        .await?,
                        &Val::Int(1),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?,
                ),
            )
            .await?;
        world
            .set(&this, "legacy_slots", NewDict::default().done())
            .await?;
        world
            .set(&this, "handoffs", NewDict::default().done())
            .await?;
        world
            .set(&this, "consumed", NewDict::default().done())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:UidGroups.handoff`
fn uid_groups_handoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let row = locals.take("row");
        let slot = locals.take("slot");
        let identity = locals.take("identity");
        let sid = item(world, &row, &text("session_id")).await?;
        let slots = world
            .call(
                &world.get(&this, "handoffs").await?,
                "setdefault",
                Args::new([identity.clone(), list(vec![])]),
            )
            .await?;
        let index = world
            .call(
                &world.get(&this, "consumed").await?,
                "get",
                Args::new([Val::tuple([sid.clone(), identity.clone()]), Val::Int(0)]),
            )
            .await?;
        let new_1 = op(world, Op::Add, &index, &Val::Int(1)).await?;
        put_item(
            world,
            &world.get(&this, "consumed").await?,
            &Val::tuple([sid.clone(), identity.clone()]),
            new_1,
        )
        .await?;
        if equal(
            world,
            &index,
            &call(world, "builtins:len", Args::new([slots.clone()])).await?,
        )
        .await?
        {
            world
                .call(&slots, "append", Args::new([slot.clone()]))
                .await?;
        }
        item(world, &slots, &index).await
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:UidGroups.key`
fn uid_groups_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(Val::tuple([
            if contains(
                world,
                &world.call(&row, "keys", Args::default()).await?,
                &text("session_id"),
            )
            .await?
            {
                item(world, &row, &text("session_id")).await?
            } else {
                Val::None
            },
            item(world, &row, &text("message_uid")).await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:UidGroups.slot`
fn uid_groups_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let row = locals.take("row");
        let members = locals.take("members");
        if !(world
            .is_true(&item(world, &row, &text("active")).await?)
            .await?)
            && (contains(
                world,
                &world.call(&row, "keys", Args::default()).await?,
                &text("display_order"),
            )
            .await?)
            && (ordered(
                world,
                &{
                    let first_1 = item(world, &row, &text("display_order")).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Int(0)
                    }
                },
                &item(world, &row, &text("id")).await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            world
                .call(
                    &world.get(&this, "legacy_slots").await?,
                    "setdefault",
                    Args::new([
                        item(world, &row, &text("display_order")).await?,
                        item(world, &row, &text("id")).await?,
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        if !(world
            .is_true(&item(world, &row, &text("message_uid")).await?)
            .await?)
        {
            return Ok(Val::tuple([
                text("row"),
                item(world, &row, &text("id")).await?,
            ]));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:is_occurrence",
                    Args::new([row.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([]));
        }
        let group = item(
            world,
            &world.get(&this, "groups").await?,
            &world.call(&this, "key", Args::new([row.clone()])).await?,
        )
        .await?;
        if equal(world, &world.get(&group, "count").await?, &Val::Int(1)).await? {
            return Ok(Val::tuple({
                let mut all_2 = Vec::new();
                all_2.push(text("uid"));
                all_2.extend(
                    world
                        .items(&world.call(&this, "key", Args::new([row.clone()])).await?)
                        .await?,
                );
                all_2
            }));
        }
        let key = Val::tuple({
            let mut all_3 = Vec::new();
            all_3.push(text("uid"));
            all_3.extend(
                world
                    .items(&world.call(&this, "key", Args::new([row.clone()])).await?)
                    .await?,
            );
            all_3
        });
        let new_4 = row.clone();
        put_item(
            world,
            &world.get(&this, "by_id").await?,
            &item(world, &row, &text("id")).await?,
            new_4,
        )
        .await?;
        let [part_5, part_6] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.uid_projection:choose",
                Args::new([group.clone(), item(world, &row, &text("id")).await?]),
            )
            .await?,
        )
        .await?;
        let takes_ = part_5;
        let _shown_ = part_6;
        if !world.is_true(&takes_).await? {
            if !members.is_none() {
                world
                    .call(
                        &world
                            .call(
                                &members,
                                "setdefault",
                                Args::new([key.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([item(world, &row, &text("id")).await?]),
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&group, "live_ids").await?]),
            )
            .await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::tuple([
                text("uid-live"),
                item(world, &row, &text("id")).await?,
            ]));
        }
        let new_7 = group.clone();
        put_item(world, &world.get(&this, "slots").await?, &key, new_7).await?;
        Ok(key.clone())
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:UidGroups.shown`
fn uid_groups_shown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let current = locals.take("current");
        let group = world
            .call(
                &world.get(&this, "slots").await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if group.is_none() {
            return Ok(current.clone());
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.uid_projection:choose",
                Args::new([group.clone(), world.get(&group, "first_id").await?]),
            )
            .await?,
        )
        .await?;
        let _takes_ = part_1;
        let shown_id = part_2;
        let row = if world.is_true(&world.get(&group, "live_ids").await?).await?
            || !(world
                .is_true(&item(world, &current, &text("active")).await?)
                .await?)
        {
            world
                .call(
                    &world.get(&this, "by_id").await?,
                    "get",
                    Args::new([shown_id.clone(), current.clone()]),
                )
                .await?
        } else {
            current.clone()
        };
        call(
            world,
            "persistence.sqlite.conversation._store.uid_projection:with_timestamp",
            Args::new([row.clone(), world.get(&group, "min_ts").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:with_timestamp`
fn with_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let ts = locals.take("ts");
        if ts.is_none()
            || (equal(world, &item(world, &row, &text("timestamp")).await?, &ts).await?)
        {
            return Ok(row.clone());
        }
        let shown_ = call(world, "builtins:dict", Args::new([row.clone()])).await?;
        put_item(world, &shown_, &text("timestamp"), ts.clone()).await?;
        Ok(shown_.clone())
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:_occurrence_sql`
fn occurrence_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".message_uid IS NOT NULL AND ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".message_uid != '' AND ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str("._compressed_summary = 0 AND (");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".active = 1 OR ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".compacted = 1) AND COALESCE(");
            shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.uid_projection:_sql_json_extract", Args::new([op(world, Op::Add, &alias, &text(".display_metadata")).await?, op(world, Op::Add, &text("$."), &world.look_up("persistence.sqlite.conversation._store.uid_projection:MODEL_ONLY_DISPLAY_METADATA_KEY").await?).await?])).await?, ' ', "").await?;
            shown_1.push_str(", 0) = 0 AND instr(COALESCE(");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".display_metadata, ''), '");
            shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.uid_projection:INFLIGHT_TASK_RESTATEMENT").await?, ' ', "").await?;
            shown_1.push_str("') = 0 AND (typeof(");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".content) != 'text' OR instr(substr(");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".content, 1, ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.uid_projection:_FRAME_SCAN")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("), '");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.uid_projection:_FRAME_LEAD")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("') = 0)");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:create_uid_index_if_empty`
fn create_uid_index_if_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cursor = locals.take("cursor");
        if world
            .call(
                &world
                    .call(
                        &cursor,
                        "execute",
                        Args::new([text("SELECT 1 FROM messages LIMIT 1")]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            world
                .call(
                    &cursor,
                    "execute",
                    Args::new([world
                        .look_up(
                            "persistence.sqlite.conversation._store.uid_projection:UID_INDEX_SQL",
                        )
                        .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:ensure_uid_index`
fn ensure_uid_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([holder.clone(), text("read_only"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
if world.is_true(&world.call(&holder, "_read_retrying_ioerr", Args::new([world.look_up("persistence.sqlite.conversation._store.uid_projection:has_uid_index").await?])).await?).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
world.call(&holder, "_execute_write", Args::new([world.closure("persistence.sqlite.conversation._store.uid_projection:ensure_uid_index.<locals>.<lambda>", &[], ensure_uid_index_lambda, vec![Param { name: "conn", kind: "", default: None }], &[])])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up(
                                    "persistence.sqlite.conversation._store.uid_projection:logger",
                                )
                                .await?,
                            "debug",
                            Args::new([text("deferred uid index build skipped")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:ensure_uid_index.<locals>.<lambda>`
fn ensure_uid_index_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok(world
            .call(
                &conn,
                "execute",
                Args::new([world
                    .look_up("persistence.sqlite.conversation._store.uid_projection:UID_INDEX_SQL")
                    .await?]),
            )
            .await?)
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:has_uid_index`
fn has_uid_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        Ok(Val::Bool(!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = ?"), Val::tuple([world.look_up("persistence.sqlite.conversation._store.uid_projection:UID_INDEX").await?])])).await?, "fetchone", Args::default()).await?.is_none()))
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:slot_sql`
fn slot_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        let first = {
            let mut shown_1 = String::new();
            shown_1.push_str("SELECT MIN(link.id) FROM messages link INDEXED BY idx_messages_display_page WHERE link.session_id = ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".session_id AND link.display_order = ");
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".display_order AND (link.active = 1 OR link.compacted = 1) AND link.active = 0 AND link.id < link.display_order");
            Val::from(shown_1)
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("CASE WHEN ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".display_order >= ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".id THEN COALESCE((");
            shown_2 += &shown(world, &first, ' ', "").await?;
            shown_2.push_str("), ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".id) WHEN ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".display_order IS NULL OR COALESCE(");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".message_uid, '') = '' THEN ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".id WHEN NOT EXISTS (SELECT 1 FROM messages owner WHERE owner.id = ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".display_order AND owner.session_id = ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".session_id AND (owner.active = 1 OR owner.compacted = 1)) THEN ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".id WHEN ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".message_uid IS NOT NULL AND ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str("._compressed_summary = 0 AND ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".display_kind IS NOT 'steer' AND EXISTS (SELECT 1 FROM messages anchor WHERE anchor.id = ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".display_order AND anchor.session_id = ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(
                ".session_id AND anchor.message_uid IS NOT NULL AND (anchor.message_uid != ",
            );
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".message_uid OR ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".active)) AND ");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                    Args::new([alias.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(" THEN ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".id ELSE ");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".display_order END");
            Val::from(shown_2)
        })
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:uid_admit_sql`
fn uid_admit_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let alias = locals.take("alias");
        let sid = locals.take("sid");
        let users_only = locals.shared("users_only");
        let indexed = locals.shared("indexed");
        let eligible = world.closure(
            "persistence.sqlite.conversation._store.uid_projection:uid_admit_sql.<locals>.eligible",
            &[],
            uid_admit_sql_eligible,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[("indexed", &indexed), ("users_only", &users_only)],
        );
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:has_uid_index",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?
        {
            let same = {
                let mut shown_1 = String::new();
                shown_1.push_str("f.session_id = ");
                shown_1 += &shown(world, &alias, ' ', "").await?;
                shown_1.push_str(".session_id AND f.message_uid IS NOT NULL AND f.message_uid = ");
                shown_1 += &shown(world, &alias, ' ', "").await?;
                shown_1.push_str(".message_uid AND ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&eligible, "__call__", Args::new([text("f")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            };
            let lives = {
                let mut shown_2 = String::new();
                shown_2.push_str("(SELECT COUNT(*) FROM messages AS f WHERE ");
                shown_2 += &shown(world, &same, ' ', "").await?;
                shown_2.push_str(" AND f.active = 1)");
                Val::from(shown_2)
            };
            let first = {
                let mut shown_3 = String::new();
                shown_3.push_str("(SELECT MIN(f.id) FROM messages AS f WHERE ");
                shown_3 += &shown(world, &same, ' ', "").await?;
                shown_3.push_str(")");
                Val::from(shown_3)
            };
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str(" AND (NOT (");
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                        Args::new([alias.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(") OR CASE WHEN ");
                shown_4 += &shown(world, &lives, ' ', "").await?;
                shown_4.push_str(" > 1 THEN ");
                shown_4 += &shown(world, &alias, ' ', "").await?;
                shown_4.push_str(".active = 1 ELSE ");
                shown_4 += &shown(world, &alias, ' ', "").await?;
                shown_4.push_str(".id = ");
                shown_4 += &shown(world, &first, ' ', "").await?;
                shown_4.push_str(" END)");
                Val::from(shown_4)
            });
        }
        let grouped = {
            let mut shown_5 = String::new();
            shown_5.push_str("SELECT f.id FROM messages AS f JOIN (SELECT g.message_uid AS uid, MIN(g.id) AS first, SUM(g.active) AS lives FROM messages AS g WHERE g.session_id = ");
            shown_5 += &shown(world, &sid, ' ', "").await?;
            shown_5.push_str(" AND ");
            shown_5 += &shown(
                world,
                &world
                    .call(&eligible, "__call__", Args::new([text("g")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str(
                " GROUP BY g.message_uid) AS grp ON f.message_uid = grp.uid WHERE f.session_id = ",
            );
            shown_5 += &shown(world, &sid, ' ', "").await?;
            shown_5.push_str(" AND ");
            shown_5 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                    Args::new([text("f")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str(
                " AND ((grp.lives > 1 AND f.active = 1) OR (grp.lives <= 1 AND f.id = grp.first))",
            );
            Val::from(shown_5)
        };
        Ok({
            let mut shown_6 = String::new();
            shown_6.push_str(" AND (NOT (");
            shown_6 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                    Args::new([alias.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_6.push_str(") OR ");
            shown_6 += &shown(world, &alias, ' ', "").await?;
            shown_6.push_str(".id IN (");
            shown_6 += &shown(world, &grouped, ' ', "").await?;
            shown_6.push_str("))");
            Val::from(shown_6)
        })
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:uid_admit_sql.<locals>.eligible`
fn uid_admit_sql_eligible(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let indexed = locals.shared("indexed");
        let users_only = locals.shared("users_only");
        op(
            world,
            Op::Add,
            &call(
                world,
                "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                Args::new([name.clone()]),
            )
            .await?,
            &call(
                world,
                "persistence.sqlite.conversation._store.uid_projection:not_a_later_copy_sql",
                Args::new([name.clone()])
                    .with("users_only", users_only.get())
                    .with("indexed", indexed.get()),
            )
            .await?,
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:search_timestamp_sql`
fn search_timestamp_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut stamp = Val::None;
        let mut join = Val::None;
        if !conn.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:has_uid_index",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            stamp = {
                let mut shown_1 = String::new();
                shown_1.push_str("(SELECT CASE WHEN SUM(f.active) <= 1 THEN MIN(f.timestamp) END FROM messages f WHERE f.session_id = m.session_id AND f.message_uid = m.message_uid AND ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                        Args::new([text("f")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.uid_projection:not_a_later_copy_sql", Args::new([text("f")])).await?, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            };
            join = text("");
        } else {
            stamp = text("clocks.earliest");
            join = {
                let mut shown_2 = String::new();
                shown_2.push_str(" LEFT JOIN (SELECT f.session_id, f.message_uid, MIN(f.timestamp) AS earliest FROM messages f WHERE ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                        Args::new([text("f")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2 += &shown(world, &call(world, "persistence.sqlite.conversation._store.uid_projection:not_a_later_copy_sql", Args::new([text("f")])).await?, ' ', "").await?;
                shown_2.push_str(" GROUP BY f.session_id, f.message_uid HAVING SUM(f.active) <= 1) clocks ON clocks.session_id = m.session_id AND clocks.message_uid = m.message_uid");
                Val::from(shown_2)
            };
        }
        Ok(Val::tuple([
            {
                let mut shown_3 = String::new();
                shown_3.push_str("CASE WHEN ");
                shown_3 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                        Args::new([text("m")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str(" THEN COALESCE(");
                shown_3 += &shown(world, &stamp, ' ', "").await?;
                shown_3.push_str(", m.timestamp) ELSE m.timestamp END");
                Val::from(shown_3)
            },
            join.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:search_representative_sql`
fn search_representative_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut first = Val::None;
        if !conn.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:has_uid_index",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            first = {
                let mut shown_1 = String::new();
                shown_1.push_str("m.id = (SELECT MIN(f.id) FROM messages f WHERE f.session_id = m.session_id AND f.message_uid = m.message_uid AND ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                        Args::new([text("f")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1 += &shown(world, &call(world, "persistence.sqlite.conversation._store.uid_projection:not_a_later_copy_sql", Args::new([text("f")])).await?, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            };
        } else {
            first = {
                let mut shown_2 = String::new();
                shown_2.push_str("m.id IN (SELECT MIN(f.id) FROM messages f WHERE ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                        Args::new([text("f")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2 += &shown(world, &call(world, "persistence.sqlite.conversation._store.uid_projection:not_a_later_copy_sql", Args::new([text("f")])).await?, ' ', "").await?;
                shown_2.push_str(" GROUP BY f.session_id, f.message_uid)");
                Val::from(shown_2)
            };
        }
        let live = {
            let mut shown_3 = String::new();
            shown_3.push_str("SELECT 1 FROM messages f WHERE f.session_id = m.session_id AND f.message_uid = m.message_uid AND f.active = 1 AND ");
            shown_3 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                    Args::new([text("f")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_3 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:not_a_later_copy_sql",
                    Args::new([text("f")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        };
        Ok({
            let mut shown_4 = String::new();
            shown_4.push_str("COALESCE(");
            shown_4 += &shown(world, &call(world, "persistence.sqlite.conversation._store.uid_projection:_sql_json_extract", Args::new([text("m.display_metadata"), op(world, Op::Add, &text("$."), &world.look_up("persistence.sqlite.conversation._store.uid_projection:MODEL_ONLY_DISPLAY_METADATA_KEY").await?).await?])).await?, ' ', "").await?;
            shown_4.push_str(", 0) = 0 AND (m.active = 1 OR COALESCE(m.display_order, m.id) <= m.id) AND (m.active = 1 OR NOT (");
            shown_4 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                    Args::new([text("m")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_4.push_str(") OR (");
            shown_4 += &shown(world, &first, ' ', "").await?;
            shown_4.push_str(" AND NOT EXISTS (");
            shown_4 += &shown(world, &live, ' ', "").await?;
            shown_4.push_str(")))");
            shown_4 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:not_a_later_copy_sql",
                    Args::new([text("m")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_4)
        })
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:shown_id_sql`
fn shown_id_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let id_expr = locals.take("id_expr");
        let users_only = locals.take("users_only");
        let indexed = locals.take("indexed");
        let live = {
            let mut shown_1 = String::new();
            shown_1.push_str("FROM messages AS f WHERE f.session_id = c.session_id AND f.message_uid = c.message_uid AND f.active = 1 AND ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                    Args::new([text("f")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:not_a_later_copy_sql",
                    Args::new([text("f")])
                        .with("users_only", users_only.clone())
                        .with("indexed", indexed.clone()),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("COALESCE((SELECT CASE WHEN (SELECT COUNT(*) ");
            shown_2 += &shown(world, &live, ' ', "").await?;
            shown_2.push_str(") = 1 THEN (SELECT f.id ");
            shown_2 += &shown(world, &live, ' ', "").await?;
            shown_2.push_str(") END FROM messages AS c WHERE c.id = ");
            shown_2 += &shown(world, &id_expr, ' ', "").await?;
            shown_2.push_str(" AND ");
            shown_2 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
                    Args::new([text("c")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("), ");
            shown_2 += &shown(world, &id_expr, ' ', "").await?;
            shown_2.push_str(")");
            Val::from(shown_2)
        })
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:_groups_of`
fn groups_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let uids = locals.take("uids");
        let indexed = locals.take("indexed");
        let users_only = locals.take("users_only");
        if !world.is_true(&uids).await? {
            return Ok(NewDict::default().done());
        }
        let groups = NewDict::default().done();
        let hint = if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.uid_projection:has_uid_index",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?
        {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("INDEXED BY ");
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("persistence.sqlite.conversation._store.uid_projection:UID_INDEX")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" ");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        let mut each_2 = Each::of(world, &world.call(&conn, "execute", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("SELECT f.message_uid, f.id, f.timestamp, f.active FROM messages AS f ");
shown_8 += &shown(world, &hint, ' ', "").await?;
shown_8.push_str("WHERE f.session_id = ? AND f.message_uid IN (SELECT value FROM json_each(?)) AND ");
shown_8 += &shown(world, &call(world, "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql", Args::new([text("f")])).await?, ' ', "").await?;
shown_8 += &shown(world, &call(world, "persistence.sqlite.conversation._store.uid_projection:not_a_later_copy_sql", Args::new([text("f")]).with("indexed", indexed.clone()).with("users_only", users_only.clone())).await?, ' ', "").await?;
Val::from(shown_8) }, Val::tuple([session_id.clone(), call(world, "json:dumps", Args::new([uids.clone()])).await?])])).await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5, part_6, part_7] = unpack(world, &thing_3).await?;
            let uid = part_4;
            let row_id = part_5;
            let ts = part_6;
            let active = part_7;
            if !contains(world, &groups, &uid).await? {
                put_item(
                    world,
                    &groups,
                    &uid,
                    call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:Group",
                        Args::default().with("first_id", row_id.clone()),
                    )
                    .await?,
                )
                .await?;
            }
            world
                .call(
                    &item(world, &groups, &uid).await?,
                    "add",
                    Args::new([
                        row_id.clone(),
                        ts.clone(),
                        call(world, "builtins:bool", Args::new([active.clone()])).await?,
                    ]),
                )
                .await?;
        }
        Ok(groups.clone())
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:with_earliest_timestamps`
fn with_earliest_timestamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let rows = locals.take("rows");
        let users_only = locals.take("users_only");
        let groups = call(world, "persistence.sqlite.conversation._store.uid_projection:_groups_of", Args::new([conn.clone(), session_id.clone(), list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &rows).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row_2 = thing_3;
if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.uid_projection:is_occurrence", Args::new([row_2.clone()])).await?).await?) { continue; }
all_1.push(item(world, &row_2, &text("message_uid")).await?);
}
all_1 })]).with("users_only", users_only.clone())).await?;
        let out = list(vec![]);
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            let group = if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:is_occurrence",
                        Args::new([row.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &groups,
                        "get",
                        Args::new([item(world, &row, &text("message_uid")).await?]),
                    )
                    .await?
            } else {
                Val::None
            };
            world.call(&out, "append", Args::new([if !group.is_none() && (ordered(world, &call(world, "builtins:len", Args::new([world.get(&group, "live_ids").await?])).await?, &Val::Int(1), std::cmp::Ordering::is_le).await?) { call(world, "persistence.sqlite.conversation._store.uid_projection:with_timestamp", Args::new([row.clone(), world.get(&group, "min_ts").await?])).await? } else { row.clone() }])).await?;
        }
        Ok(out.clone())
    })
}

/// `persistence.sqlite.conversation._store.uid_projection:resolve_uid_rows`
fn resolve_uid_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let rows = locals.take("rows");
        let refetch = locals.take("refetch");
        let indexed = locals.take("indexed");
        let uids = call(world, "builtins:sorted", Args::new([set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &rows).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row_2 = thing_3;
if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.uid_projection:is_occurrence", Args::new([row_2.clone()])).await?).await?) { continue; }
all_1.push(item(world, &row_2, &text("message_uid")).await?);
}
all_1 }).await?])).await?;
        if !world.is_true(&uids).await? {
            return Ok(rows.clone());
        }
        let groups = call(
            world,
            "persistence.sqlite.conversation._store.uid_projection:_groups_of",
            Args::new([conn.clone(), session_id.clone(), uids.clone()])
                .with("indexed", indexed.clone()),
        )
        .await?;
        let picks = NewDict::default().done();
        let mut row = Val::None;
        let mut group = Val::None;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            row = thing_5;
            group = if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.uid_projection:is_occurrence",
                        Args::new([row.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &groups,
                        "get",
                        Args::new([item(world, &row, &text("message_uid")).await?]),
                    )
                    .await?
            } else {
                Val::None
            };
            if !group.is_none() {
                let new_7 = Val::tuple([group.clone(), {
                    let first_6 = item(
                        world,
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.uid_projection:choose",
                            Args::new([group.clone(), item(world, &row, &text("id")).await?]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        item(world, &row, &text("id")).await?
                    }
                }]);
                put_item(world, &picks, &item(world, &row, &text("id")).await?, new_7).await?;
            }
        }
        let by_id = {
            let new_8 = NewDict::default();
            let mut each_9 = Each::of(world, &rows).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let row_2 = thing_10;
                new_8.put(item(world, &row_2, &text("id")).await?, row_2.clone());
            }
            new_8.done()
        };
        world
            .call(
                &by_id,
                "update",
                Args::new([world
                    .call(
                        &refetch,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:sorted",
                            Args::new([op(
                                world,
                                Op::Sub,
                                &set(world, {
                                    let mut all_11 = Vec::new();
                                    let mut each_12 = Each::of(
                                        world,
                                        &world.call(&picks, "values", Args::default()).await?,
                                    )
                                    .await?;
                                    while let Some(thing_13) = each_12.next(world).await? {
                                        let [part_14, part_15] = unpack(world, &thing_13).await?;
                                        let _g = part_14;
                                        let shown_2 = part_15;
                                        all_11.push(shown_2.clone());
                                    }
                                    all_11
                                })
                                .await?,
                                &world.call(&by_id, "keys", Args::default()).await?,
                            )
                            .await?]),
                        )
                        .await?]),
                    )
                    .await?]),
            )
            .await?;
        let out = list(vec![]);
        let mut each_16 = Each::of(world, &rows).await?;
        while let Some(thing_17) = each_16.next(world).await? {
            row = thing_17;
            if !contains(world, &picks, &item(world, &row, &text("id")).await?).await? {
                world.call(&out, "append", Args::new([row.clone()])).await?;
                continue;
            }
            let [part_18, part_19] = unpack(
                world,
                &item(world, &picks, &item(world, &row, &text("id")).await?).await?,
            )
            .await?;
            group = part_18;
            let shown_ = part_19;
            let mut target = world
                .call(&by_id, "get", Args::new([shown_.clone(), row.clone()]))
                .await?;
            if (!is_same(&target, &row))
                && (contains(
                    world,
                    &world.call(&row, "keys", Args::default()).await?,
                    &text("display_order"),
                )
                .await?)
            {
                target = call(
                    world,
                    "builtins:dict",
                    Args::new([target.clone()]).with(
                        "display_order",
                        item(world, &row, &text("display_order")).await?,
                    ),
                )
                .await?;
            }
            world.call(&out, "append", Args::new([if ordered(world, &call(world, "builtins:len", Args::new([world.get(&group, "live_ids").await?])).await?, &Val::Int(1), std::cmp::Ordering::is_le).await? { call(world, "persistence.sqlite.conversation._store.uid_projection:with_timestamp", Args::new([target.clone(), world.get(&group, "min_ts").await?])).await? } else { target.clone() }])).await?;
        }
        Ok(out.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.uid_projection:Group.add",
        group_add
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:choose",
        choose
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:_is_model_only",
        is_model_only
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:is_occurrence",
        is_occurrence
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:UidGroups.__init__",
        uid_groups_init
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:UidGroups.handoff",
        uid_groups_handoff
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:UidGroups.key",
        uid_groups_key
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:UidGroups.slot",
        uid_groups_slot
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:UidGroups.shown",
        uid_groups_shown
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:with_timestamp",
        with_timestamp
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:_occurrence_sql",
        occurrence_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:create_uid_index_if_empty",
        create_uid_index_if_empty
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:ensure_uid_index",
        ensure_uid_index
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:ensure_uid_index.<locals>.<lambda>",
        ensure_uid_index_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:has_uid_index",
        has_uid_index
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:slot_sql",
        slot_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:uid_admit_sql",
        uid_admit_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:uid_admit_sql.<locals>.eligible",
        uid_admit_sql_eligible
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:search_timestamp_sql",
        search_timestamp_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:search_representative_sql",
        search_representative_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:shown_id_sql",
        shown_id_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:_groups_of",
        groups_of
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:with_earliest_timestamps",
        with_earliest_timestamps
    ),
    code!(
        "persistence.sqlite.conversation._store.uid_projection:resolve_uid_rows",
        resolve_uid_rows
    ),
];
