//! `hermes_cli.kanban_db_notify` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_notify:_sub_key`
fn sub_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        Ok(Val::tuple([
            task_id.clone(),
            platform.clone(),
            chat_id.clone(),
            {
                let first_1 = thread_id.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            },
        ]))
    })
}

/// `hermes_cli.kanban_db_notify:_encode_notify_delivery_metadata`
fn encode_notify_delivery_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metadata = locals.take("metadata");
        if !(world
            .is_instance(
                &metadata,
                &world.look_up("hermes_cli.kanban_db_notify:Mapping").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let clean = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&metadata, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!value.is_none()
                    && world
                        .is_instance(
                            &value,
                            &world
                                .look_up("hermes_cli.kanban_db_notify:_SCALAR_TYPES")
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                new_1.put(
                    call(world, "builtins:str", Args::new([key.clone()])).await?,
                    value.clone(),
                );
            }
            new_1.done()
        };
        if !world.is_true(&clean).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "json:dumps",
            Args::new([clean.clone()])
                .with("sort_keys", Val::Bool(true))
                .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_notify:_decode_notify_delivery_metadata`
fn decode_notify_delivery_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        if world
            .is_instance(
                &raw,
                &world.look_up("hermes_cli.kanban_db_notify:Mapping").await?,
            )
            .await?
        {
            return call(world, "builtins:dict", Args::new([raw.clone()])).await;
        }
        if !world.is_true(&raw).await? {
            return Ok(NewDict::default().done());
        }
        let mut data = Val::None;
        let mut done_1 = block(async {
            data = call(
                world,
                "json:loads",
                Args::new([call(world, "builtins:str", Args::new([raw.clone()])).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 =
                Each::of(world, &world.call(&data, "items", Args::default()).await?).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let key = part_6;
                let value = part_7;
                if !(world
                    .is_instance(
                        &value,
                        &world
                            .look_up("hermes_cli.kanban_db_notify:_SCALAR_TYPES")
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                new_3.put(
                    call(world, "builtins:str", Args::new([key.clone()])).await?,
                    value.clone(),
                );
            }
            new_3.done()
        })
    })
}

/// `hermes_cli.kanban_db_notify:add_notify_sub`
fn add_notify_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let user_id = locals.take("user_id");
        let user_id_alt = locals.take("user_id_alt");
        let chat_type = locals.take("chat_type");
        let notifier_profile = locals.take("notifier_profile");
        let delivery_mode = locals.take("delivery_mode");
        let delivery_metadata = locals.take("delivery_metadata");
        let valid_mode = if contains(
            world,
            &world
                .look_up("hermes_cli.kanban_db_notify:_NOTIFY_DELIVERY_MODES")
                .await?,
            &delivery_mode,
        )
        .await?
        {
            delivery_mode.clone()
        } else {
            Val::None
        };
        let insert_mode = {
            let first_1 = valid_mode.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                if equal(world, &platform, &text("api_server")).await? {
                    text("notify+wake")
                } else {
                    text("notify")
                }
            }
        };
        let key = call(
            world,
            "hermes_cli.kanban_db_notify:_sub_key",
            Args::new([
                task_id.clone(),
                platform.clone(),
                chat_id.clone(),
                thread_id.clone(),
            ]),
        )
        .await?;
        let scope_2 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
let existing = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &text("SELECT delivery_metadata FROM kanban_notify_subs "), &world.look_up("hermes_cli.kanban_db_notify:_SUB_KEY_WHERE").await?).await?, key.clone()])).await?, "fetchone", Args::default()).await?;
let existing_metadata = if world.is_true(&existing).await? { call(world, "hermes_cli.kanban_db_notify:_decode_notify_delivery_metadata", Args::new([item(world, &existing, &text("delivery_metadata")).await?])).await? } else { NewDict::default().done() };
let merged_metadata = call(world, "builtins:dict", Args::new([existing_metadata.clone()])).await?;
if world.is_true(&delivery_metadata).await? {
world.call(&merged_metadata, "update", Args::new([delivery_metadata.clone()])).await?;
}
if world.is_true(&chat_type).await? {
put_item(world, &merged_metadata, &text("chat_type"), chat_type.clone()).await?;
}
let metadata_json = if world.is_true(&merged_metadata).await? { call(world, "hermes_cli.kanban_db_notify:_encode_notify_delivery_metadata", Args::new([merged_metadata.clone()])).await? } else { Val::None };
world.call(&conn, "execute", Args::new([text("\n            INSERT OR IGNORE INTO kanban_notify_subs\n                (task_id, platform, chat_id, thread_id, user_id, user_id_alt,\n                 chat_type, notifier_profile, delivery_mode, delivery_metadata,\n                 created_at, last_event_id)\n            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,\n                    COALESCE((SELECT MAX(id) FROM task_events WHERE task_id = ?), 0))\n            "), Val::tuple({ let mut all_4 = Vec::new();
all_4.extend(world.items(&key).await?);
all_4.push(user_id.clone());
all_4.push(user_id_alt.clone());
all_4.push({ let first_5 = chat_type.clone();
if world.is_true(&first_5).await? { first_5 } else { text("dm") } });
all_4.push(notifier_profile.clone());
all_4.push(insert_mode.clone());
all_4.push(metadata_json.clone());
all_4.push(call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await?);
all_4.push(task_id.clone());
all_4 })])).await?;
let mut each_6 = Each::of(world, &Val::tuple([Val::tuple([text("chat_type"), chat_type.clone(), Val::Bool(false)]), Val::tuple([text("user_id"), user_id.clone(), Val::Bool(true)]), Val::tuple([text("user_id_alt"), user_id_alt.clone(), Val::Bool(true)]), Val::tuple([text("notifier_profile"), notifier_profile.clone(), Val::Bool(true)]), Val::tuple([text("delivery_mode"), valid_mode.clone(), Val::Bool(false)]), Val::tuple([text("delivery_metadata"), metadata_json.clone(), Val::Bool(false)])])).await?;
while let Some(thing_7) = each_6.next(world).await? {
let [part_8, part_9, part_10] = unpack(world, &thing_7).await?;
let column = part_8;
let value = part_9;
let fill_only = part_10;
if !world.is_true(&value).await? {
continue;
}
let guard = if world.is_true(&fill_only).await? { { let mut shown_11 = String::new();
shown_11.push_str(" AND (");
shown_11 += &shown(world, &column, ' ', "").await?;
shown_11.push_str(" IS NULL OR ");
shown_11 += &shown(world, &column, ' ', "").await?;
shown_11.push_str(" = '')");
Val::from(shown_11) } } else { text("") };
world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_12 = String::new();
shown_12.push_str("UPDATE kanban_notify_subs SET ");
shown_12 += &shown(world, &column, ' ', "").await?;
shown_12.push_str(" = ? ");
Val::from(shown_12) }, &world.look_up("hermes_cli.kanban_db_notify:_SUB_KEY_WHERE").await?).await?, &guard).await?, Val::tuple({ let mut all_13 = Vec::new();
all_13.push(value.clone());
all_13.extend(world.items(&key).await?);
all_13 })])).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_notify:_notify_profile_filter`
fn notify_profile_filter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let notifier_profiles = locals.take("notifier_profiles");
        let include_unowned = locals.take("include_unowned");
        if notifier_profiles.is_none() {
            return Ok(Val::tuple([text(""), list(vec![])]));
        }
        let profiles = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &notifier_profiles).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let p = thing_3;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([p.clone()])).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(
                        world
                            .call(
                                &call(world, "builtins:str", Args::new([p.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    );
                }
                all_1
            })
            .await?]),
        )
        .await?;
        let clauses = list(vec![]);
        let params = list(vec![]);
        if world.is_true(&profiles).await? {
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("notifier_profile IN ("),
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([list({
                                        let mut all_4 = Vec::new();
                                        let mut each_5 = Each::of(world, &profiles).await?;
                                        while let Some(thing_6) = each_5.next(world).await? {
                                            let _unused = thing_6;
                                            all_4.push(text("?"));
                                        }
                                        all_4
                                    })]),
                                )
                                .await?,
                        )
                        .await?,
                        &text(")"),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(&params, "extend", Args::new([profiles.clone()]))
                .await?;
        }
        if world.is_true(&include_unowned).await? {
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([text("notifier_profile IS NULL OR notifier_profile = ''")]),
                )
                .await?;
        }
        if !world.is_true(&clauses).await? {
            return Ok(Val::tuple([text("0"), list(vec![])]));
        }
        Ok(Val::tuple([
            op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &text("("),
                    &world
                        .call(&text(") OR ("), "join", Args::new([clauses.clone()]))
                        .await?,
                )
                .await?,
                &text(")"),
            )
            .await?,
            params.clone(),
        ]))
    })
}

/// `hermes_cli.kanban_db_notify:list_notify_subs`
fn list_notify_subs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let notifier_profiles = locals.take("notifier_profiles");
        let include_unowned = locals.take("include_unowned");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_notify:_notify_profile_filter",
                Args::new([notifier_profiles.clone()])
                    .with("include_unowned", include_unowned.clone()),
            )
            .await?,
        )
        .await?;
        let owner_where = part_1;
        let owner_params = part_2;
        let where_ = list(vec![]);
        let params = list(vec![]);
        if !task_id.is_none() {
            world
                .call(&where_, "append", Args::new([text("task_id = ?")]))
                .await?;
            world
                .call(&params, "append", Args::new([task_id.clone()]))
                .await?;
        }
        if world.is_true(&owner_where).await? {
            world
                .call(&where_, "append", Args::new([owner_where.clone()]))
                .await?;
            world
                .call(&params, "extend", Args::new([owner_params.clone()]))
                .await?;
        }
        let mut sql = text("SELECT * FROM kanban_notify_subs");
        if world.is_true(&where_).await? {
            sql = change(
                world,
                Op::Add,
                &sql,
                &op(
                    world,
                    Op::Add,
                    &text(" WHERE "),
                    &world
                        .call(
                            &text(" AND "),
                            "join",
                            Args::new([list({
                                let mut all_3 = Vec::new();
                                let mut each_4 = Each::of(world, &where_).await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let clause = thing_5;
                                    all_3.push({
                                        let mut shown_6 = String::new();
                                        shown_6.push_str("(");
                                        shown_6 += &shown(world, &clause, ' ', "").await?;
                                        shown_6.push_str(")");
                                        Val::from(shown_6)
                                    });
                                }
                                all_3
                            })]),
                        )
                        .await?,
                )
                .await?,
            )
            .await?;
        }
        let out = list(vec![]);
        let mut each_7 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                        .await?,
                    "fetchall",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let row = thing_8;
            let item_ = call(world, "builtins:dict", Args::new([row.clone()])).await?;
            if contains(world, &item_, &text("delivery_metadata")).await? {
                put_item(
                    world,
                    &item_,
                    &text("delivery_metadata"),
                    call(
                        world,
                        "hermes_cli.kanban_db_notify:_decode_notify_delivery_metadata",
                        Args::new([world
                            .call(&item_, "get", Args::new([text("delivery_metadata")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?;
            }
            world
                .call(&out, "append", Args::new([item_.clone()]))
                .await?;
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.kanban_db_notify:count_notify_subs`
fn count_notify_subs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let board = locals.take("board");
        let notifier_profiles = locals.take("notifier_profiles");
        let include_unowned = locals.take("include_unowned");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let path = if !db_path.is_none() {
            db_path.clone()
        } else {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                    "kanban_db_path",
                    Args::default().with("board", board.clone()),
                )
                .await?
        };
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_notify:_notify_profile_filter",
                Args::new([notifier_profiles.clone()])
                    .with("include_unowned", include_unowned.clone()),
            )
            .await?,
        )
        .await?;
        let owner_where = part_1;
        let owner_params = part_2;
        let clauses = list(vec![]);
        let params = list(vec![]);
        if world.is_true(&owner_where).await? {
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("(");
                        shown_3 += &shown(world, &owner_where, ' ', "").await?;
                        shown_3.push_str(")");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            world
                .call(&params, "extend", Args::new([owner_params.clone()]))
                .await?;
        }
        let mut each_4 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("LOWER(platform) = LOWER(?)"), platform.clone()]),
                Val::tuple([text("chat_id = ?"), chat_id.clone()]),
                Val::tuple([text("thread_id = ?"), thread_id.clone()]),
            ]),
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let clause = part_6;
            let value = part_7;
            if !value.is_none() {
                world
                    .call(&clauses, "append", Args::new([clause.clone()]))
                    .await?;
                world
                    .call(&params, "append", Args::new([value.clone()]))
                    .await?;
            }
        }
        let mut query = text("SELECT COUNT(*) FROM kanban_notify_subs");
        if world.is_true(&clauses).await? {
            query = change(
                world,
                Op::Add,
                &query,
                &op(
                    world,
                    Op::Add,
                    &text(" WHERE "),
                    &world
                        .call(&text(" AND "), "join", Args::new([clauses.clone()]))
                        .await?,
                )
                .await?,
            )
            .await?;
        }
        let conn = call(
            world,
            "sqlite3:connect",
            Args::new([op(
                world,
                Op::Add,
                &world
                    .call(
                        &world.call(&path, "resolve", Args::default()).await?,
                        "as_uri",
                        Args::default(),
                    )
                    .await?,
                &text("?mode=ro"),
            )
            .await?])
            .with("uri", Val::Bool(true)),
        )
        .await?;
        let done_8 = block(async {
            let mut row = Val::None;
            let mut done_9 = block(async {
                row = world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([query.clone(), params.clone()]))
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(
                    world,
                    &error_10,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    let exc = Val::from(error_10.clone());
                    done_9 = block(async {
                        if contains(
                            world,
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &text("no such table"),
                        )
                        .await?
                        {
                            return Ok(Flow::Return(Val::Int(0)));
                        }
                        return Err(error_10.clone());
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(if world.is_true(&row).await? {
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &Val::Int(0)).await?]),
                )
                .await?
            } else {
                Val::Int(0)
            }));
        })
        .await;
        let end_11 = block(async {
            world.call(&conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_11 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_notify:remove_notify_sub`
fn remove_notify_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let mut cur = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            cur = world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        op(
                            world,
                            Op::Add,
                            &text("DELETE FROM kanban_notify_subs "),
                            &world
                                .look_up("hermes_cli.kanban_db_notify:_SUB_KEY_WHERE")
                                .await?,
                        )
                        .await?,
                        call(
                            world,
                            "hermes_cli.kanban_db_notify:_sub_key",
                            Args::new([
                                task_id.clone(),
                                platform.clone(),
                                chat_id.clone(),
                                thread_id.clone(),
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            ordered(
                world,
                &world.get(&cur, "rowcount").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.kanban_db_notify:retarget_notify_subs`
fn retarget_notify_subs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let platform = locals.take("platform");
        let from_chat_ids = locals.take("from_chat_ids");
        let to_chat_id = locals.take("to_chat_id");
        let ids = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &from_chat_ids).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let c = thing_3;
                    if !(world.is_true(&c).await? && (!equal(world, &c, &to_chat_id).await?)) {
                        continue;
                    }
                    all_1.push(c.clone());
                }
                all_1
            })
            .await?]),
        )
        .await?;
        if !world.is_true(&ids).await? {
            return Ok(Val::Int(0));
        }
        let mut moved = Val::Int(0);
        let scope_4 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
let mut each_6 = Each::of(world, &call(world, "builtins:range", Args::new([Val::Int(0), call(world, "builtins:len", Args::new([ids.clone()])).await?, Val::Int(500)])).await?).await?;
while let Some(thing_7) = each_6.next(world).await? {
let start = thing_7;
let chunk = item(world, &ids, &slice(world, start.clone(), op(world, Op::Add, &start, &Val::Int(500)).await?, Val::None).await?).await?;
let where_ = { let mut shown_8 = String::new();
shown_8.push_str("LOWER(platform) = LOWER(?) AND chat_id IN (");
shown_8 += &shown(world, &world.call(&text(","), "join", Args::new([op(world, Op::Mul, &text("?"), &call(world, "builtins:len", Args::new([chunk.clone()])).await?).await?])).await?, ' ', "").await?;
shown_8.push_str(")");
Val::from(shown_8) };
moved = change(world, Op::Add, &moved, &world.get(&world.call(&conn, "execute", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("UPDATE OR IGNORE kanban_notify_subs SET chat_id = ? WHERE ");
shown_9 += &shown(world, &where_, ' ', "").await?;
Val::from(shown_9) }, Val::tuple({ let mut all_10 = Vec::new();
all_10.push(to_chat_id.clone());
all_10.push(platform.clone());
all_10.extend(world.items(&chunk).await?);
all_10 })])).await?, "rowcount").await?).await?;
world.call(&conn, "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("DELETE FROM kanban_notify_subs WHERE ");
shown_11 += &shown(world, &where_, ' ', "").await?;
Val::from(shown_11) }, Val::tuple({ let mut all_12 = Vec::new();
all_12.push(platform.clone());
all_12.extend(world.items(&chunk).await?);
all_12 })])).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(moved.clone())
    })
}

/// `hermes_cli.kanban_db_notify:purge_stale_done_notify_subs`
fn purge_stale_done_notify_subs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let max_age_days = locals.take("max_age_days");
        let mut days = Val::None;
        let mut done_1 = block(async {
            days = call(world, "builtins:int", Args::new([max_age_days.clone()])).await?;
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
                    days = Val::Int(30);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if ordered(world, &days, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(Val::Int(0));
        }
        let cutoff = op(
            world,
            Op::Sub,
            &call(
                world,
                "builtins:int",
                Args::new([call(world, "time:time", Args::default()).await?]),
            )
            .await?,
            &op(world, Op::Mul, &days, &Val::Int(86_400)).await?,
        )
        .await?;
        let mut cur = Val::None;
        let scope_3 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
cur = world.call(&conn, "execute", Args::new([text("DELETE FROM kanban_notify_subs WHERE task_id IN ( SELECT t.id FROM tasks t WHERE t.status IN ('done', 'blocked') AND COALESCE(  (SELECT MAX(e.created_at) FROM task_events e   WHERE e.task_id = t.id),  t.completed_at, t.created_at, 0 ) < ?)"), Val::tuple([cutoff.clone()])])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:int",
            Args::new([{
                let first_5 = world.get(&cur, "rowcount").await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.kanban_db_notify:_notify_cursor`
fn notify_cursor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &text("SELECT last_event_id FROM kanban_notify_subs "),
                                &world
                                    .look_up("hermes_cli.kanban_db_notify:_SUB_KEY_WHERE")
                                    .await?,
                            )
                            .await?,
                            call(
                                world,
                                "hermes_cli.kanban_db_notify:_sub_key",
                                Args::new([
                                    task_id.clone(),
                                    platform.clone(),
                                    chat_id.clone(),
                                    thread_id.clone(),
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        Ok(if row.is_none() {
            Val::None
        } else {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("last_event_id")).await?]),
            )
            .await?
        })
    })
}

/// `hermes_cli.kanban_db_notify:unseen_events_for_sub`
fn unseen_events_for_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let kinds = locals.take("kinds");
        let cursor = call(
            world,
            "hermes_cli.kanban_db_notify:_notify_cursor",
            Args::new([
                conn.clone(),
                task_id.clone(),
                platform.clone(),
                chat_id.clone(),
                thread_id.clone(),
            ]),
        )
        .await?;
        if cursor.is_none() {
            return Ok(Val::tuple([Val::Int(0), list(vec![])]));
        }
        let kind_list = if world.is_true(&kinds).await? {
            call(world, "builtins:list", Args::new([kinds.clone()])).await?
        } else {
            Val::None
        };
        let q = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("SELECT * FROM task_events WHERE task_id = ? AND id > ? "),
                &if world.is_true(&kind_list).await? {
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("AND kind IN ("),
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([op(
                                        world,
                                        Op::Mul,
                                        &text("?"),
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([kind_list.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                        )
                        .await?,
                        &text(") "),
                    )
                    .await?
                } else {
                    text("")
                },
            )
            .await?,
            &text("ORDER BY id ASC"),
        )
        .await?;
        let params = list(vec![task_id.clone(), cursor.clone()]);
        if world.is_true(&kind_list).await? {
            world
                .call(&params, "extend", Args::new([kind_list.clone()]))
                .await?;
        }
        let rows = world
            .call(
                &world
                    .call(&conn, "execute", Args::new([q.clone(), params.clone()]))
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        let out = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                all_1.push(
                    world
                        .call(
                            &world
                                .get(
                                    &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                                    "Event",
                                )
                                .await?,
                            "from_row",
                            Args::new([r.clone()]),
                        )
                        .await?,
                );
            }
            all_1
        });
        let max_id = call(
            world,
            "builtins:max",
            Args::new([list({
                let mut all_4 = Vec::new();
                all_4.push(cursor.clone());
                all_4.extend(
                    world
                        .items(
                            &world
                                .iterator(&list({
                                    let mut all_5 = Vec::new();
                                    let mut each_6 = Each::of(world, &rows).await?;
                                    while let Some(thing_7) = each_6.next(world).await? {
                                        let r = thing_7;
                                        all_5.push(
                                            call(
                                                world,
                                                "builtins:int",
                                                Args::new([item(world, &r, &text("id")).await?]),
                                            )
                                            .await?,
                                        );
                                    }
                                    all_5
                                }))
                                .await?,
                        )
                        .await?,
                );
                all_4
            })]),
        )
        .await?;
        Ok(Val::tuple([max_id.clone(), out.clone()]))
    })
}

/// `hermes_cli.kanban_db_notify:claim_unseen_events_for_sub`
fn claim_unseen_events_for_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let kinds = locals.take("kinds");
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let old_cursor = call(
                world,
                "hermes_cli.kanban_db_notify:_notify_cursor",
                Args::new([
                    conn.clone(),
                    task_id.clone(),
                    platform.clone(),
                    chat_id.clone(),
                    thread_id.clone(),
                ]),
            )
            .await?;
            if old_cursor.is_none() {
                return Ok(Flow::Return(Val::tuple([
                    Val::Int(0),
                    Val::Int(0),
                    list(vec![]),
                ])));
            }
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_db_notify:unseen_events_for_sub",
                    Args::new([conn.clone()])
                        .with("task_id", task_id.clone())
                        .with("platform", platform.clone())
                        .with("chat_id", chat_id.clone())
                        .with("thread_id", thread_id.clone())
                        .with("kinds", kinds.clone()),
                )
                .await?,
            )
            .await?;
            let new_cursor = part_3;
            let events = part_4;
            if !world.is_true(&events).await? {
                return Ok(Flow::Return(Val::tuple([
                    old_cursor.clone(),
                    old_cursor.clone(),
                    list(vec![]),
                ])));
            }
            call(
                world,
                "hermes_cli.kanban_db_notify:_cas_cursor",
                Args::new([
                    conn.clone(),
                    call(
                        world,
                        "hermes_cli.kanban_db_notify:_sub_key",
                        Args::new([
                            task_id.clone(),
                            platform.clone(),
                            chat_id.clone(),
                            thread_id.clone(),
                        ]),
                    )
                    .await?,
                    new_cursor.clone(),
                    old_cursor.clone(),
                ]),
            )
            .await?;
            return Ok(Flow::Return(Val::tuple([
                old_cursor.clone(),
                new_cursor.clone(),
                events.clone(),
            ])));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_notify:_cas_cursor`
fn cas_cursor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.take("key");
        let new_cursor = locals.take("new_cursor");
        let expected = locals.take("expected");
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("UPDATE kanban_notify_subs SET last_event_id = ? "),
                            &world
                                .look_up("hermes_cli.kanban_db_notify:_SUB_KEY_WHERE")
                                .await?,
                        )
                        .await?,
                        &text(" AND last_event_id = ?"),
                    )
                    .await?,
                    Val::tuple({
                        let mut all_1 = Vec::new();
                        all_1.push(
                            call(world, "builtins:int", Args::new([new_cursor.clone()])).await?,
                        );
                        all_1.extend(world.items(&key).await?);
                        all_1.push(
                            call(world, "builtins:int", Args::new([expected.clone()])).await?,
                        );
                        all_1
                    }),
                ]),
            )
            .await
    })
}

/// `hermes_cli.kanban_db_notify:advance_notify_cursor`
fn advance_notify_cursor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let new_cursor = locals.take("new_cursor");
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        op(
                            world,
                            Op::Add,
                            &text("UPDATE kanban_notify_subs SET last_event_id = ? "),
                            &world
                                .look_up("hermes_cli.kanban_db_notify:_SUB_KEY_WHERE")
                                .await?,
                        )
                        .await?,
                        Val::tuple({
                            let mut all_3 = Vec::new();
                            all_3.push(
                                call(world, "builtins:int", Args::new([new_cursor.clone()]))
                                    .await?,
                            );
                            all_3.extend(
                                world
                                    .items(
                                        &call(
                                            world,
                                            "hermes_cli.kanban_db_notify:_sub_key",
                                            Args::new([
                                                task_id.clone(),
                                                platform.clone(),
                                                chat_id.clone(),
                                                thread_id.clone(),
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                            );
                            all_3
                        }),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_notify:record_notify_ping`
fn record_notify_ping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let event_id = locals.take("event_id");
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
world.call(&conn, "execute", Args::new([op(world, Op::Add, &text("UPDATE kanban_notify_subs SET last_ping_event_id = MAX(last_ping_event_id, ?) "), &world.look_up("hermes_cli.kanban_db_notify:_SUB_KEY_WHERE").await?).await?, Val::tuple({ let mut all_3 = Vec::new();
all_3.push(call(world, "builtins:int", Args::new([event_id.clone()])).await?);
all_3.extend(world.items(&call(world, "hermes_cli.kanban_db_notify:_sub_key", Args::new([task_id.clone(), platform.clone(), chat_id.clone(), thread_id.clone()])).await?).await?);
all_3 })])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_notify:rewind_notify_cursor`
fn rewind_notify_cursor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let claimed_cursor = locals.take("claimed_cursor");
        let old_cursor = locals.take("old_cursor");
        let mut cur = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_db_notify:_kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            cur = call(
                world,
                "hermes_cli.kanban_db_notify:_cas_cursor",
                Args::new([
                    conn.clone(),
                    call(
                        world,
                        "hermes_cli.kanban_db_notify:_sub_key",
                        Args::new([
                            task_id.clone(),
                            platform.clone(),
                            chat_id.clone(),
                            thread_id.clone(),
                        ]),
                    )
                    .await?,
                    old_cursor.clone(),
                    claimed_cursor.clone(),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            ordered(
                world,
                &world.get(&cur, "rowcount").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_db_notify:_sub_key", sub_key),
    code!(
        "hermes_cli.kanban_db_notify:_encode_notify_delivery_metadata",
        encode_notify_delivery_metadata
    ),
    code!(
        "hermes_cli.kanban_db_notify:_decode_notify_delivery_metadata",
        decode_notify_delivery_metadata
    ),
    code!("hermes_cli.kanban_db_notify:add_notify_sub", add_notify_sub),
    code!(
        "hermes_cli.kanban_db_notify:_notify_profile_filter",
        notify_profile_filter
    ),
    code!(
        "hermes_cli.kanban_db_notify:list_notify_subs",
        list_notify_subs
    ),
    code!(
        "hermes_cli.kanban_db_notify:count_notify_subs",
        count_notify_subs
    ),
    code!(
        "hermes_cli.kanban_db_notify:remove_notify_sub",
        remove_notify_sub
    ),
    code!(
        "hermes_cli.kanban_db_notify:retarget_notify_subs",
        retarget_notify_subs
    ),
    code!(
        "hermes_cli.kanban_db_notify:purge_stale_done_notify_subs",
        purge_stale_done_notify_subs
    ),
    code!("hermes_cli.kanban_db_notify:_notify_cursor", notify_cursor),
    code!(
        "hermes_cli.kanban_db_notify:unseen_events_for_sub",
        unseen_events_for_sub
    ),
    code!(
        "hermes_cli.kanban_db_notify:claim_unseen_events_for_sub",
        claim_unseen_events_for_sub
    ),
    code!("hermes_cli.kanban_db_notify:_cas_cursor", cas_cursor),
    code!(
        "hermes_cli.kanban_db_notify:advance_notify_cursor",
        advance_notify_cursor
    ),
    code!(
        "hermes_cli.kanban_db_notify:record_notify_ping",
        record_notify_ping
    ),
    code!(
        "hermes_cli.kanban_db_notify:rewind_notify_cursor",
        rewind_notify_cursor
    ),
];
