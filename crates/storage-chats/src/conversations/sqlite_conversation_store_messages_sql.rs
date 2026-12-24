//! `persistence.sqlite.conversation._store.messages_sql` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.messages_sql:_lineage_rows_sql`
fn lineage_rows_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let columns = locals.take("columns");
        let session_ids = locals.take("session_ids");
        let row_filter = locals.take("row_filter");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("SELECT ");
            shown_1 += &shown(world, &columns, ' ', "").await?;
            shown_1.push_str(
                " FROM messages WHERE id IN (SELECT id FROM messages WHERE session_id IN (",
            );
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.messages_sql:_placeholders",
                    Args::new([session_ids.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            shown_1 += &shown(world, &row_filter, ' ', "").await?;
            shown_1.push_str(") ORDER BY id");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_coerce_timestamp`
fn coerce_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        let result = call(
            world,
            "persistence.sqlite.conversation._store.messages_sql:coerce_epoch",
            Args::new([value.clone()]).with("field", text("message timestamp")),
        )
        .await?;
        if result.is_none() {
            return Ok(default.clone());
        }
        Ok(if equal(world, &result, &Val::Float(0.0)).await? {
            Val::Float(0.0)
        } else {
            result.clone()
        })
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_max_active_timestamp`
fn max_active_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let exclude_ids = locals.take("exclude_ids");
        let exclude = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = exclude_ids.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let i = thing_3;
                if !(world.is_instance(&i, &world.name("builtins:int")?).await?) {
                    continue;
                }
                all_1.push(i.clone());
            }
            all_1
        });
        let mut sql =
            text("SELECT MAX(timestamp) FROM messages WHERE session_id = ? AND active = 1");
        let params = list(vec![session_id.clone()]);
        if world.is_true(&exclude).await? {
            sql = change(
                world,
                Op::Add,
                &sql,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &text(" AND id NOT IN ("),
                        &world
                            .call(
                                &text(","),
                                "join",
                                Args::new([list({
                                    let mut all_5 = Vec::new();
                                    let mut each_6 = Each::of(world, &exclude).await?;
                                    while let Some(thing_7) = each_6.next(world).await? {
                                        let _unused = thing_7;
                                        all_5.push(text("?"));
                                    }
                                    all_5
                                })]),
                            )
                            .await?,
                    )
                    .await?,
                    &text(")"),
                )
                .await?,
            )
            .await?;
            world
                .call(&params, "extend", Args::new([exclude.clone()]))
                .await?;
        }
        let row = world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages_sql:coerce_epoch",
            Args::new([if row.is_none() {
                Val::None
            } else {
                item(world, &row, &Val::Int(0)).await?
            }])
            .with("field", text("message timestamp")),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_min_timestamp`
fn min_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let ids = locals.take("ids");
        if !world.is_true(&ids).await? {
            return Ok(Val::None);
        }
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
                                &op(
                                    world,
                                    Op::Add,
                                    &text("SELECT MIN(timestamp) FROM messages WHERE id IN ("),
                                    &world
                                        .call(
                                            &text(","),
                                            "join",
                                            Args::new([list({
                                                let mut all_1 = Vec::new();
                                                let mut each_2 = Each::of(world, &ids).await?;
                                                while let Some(thing_3) = each_2.next(world).await?
                                                {
                                                    let _unused = thing_3;
                                                    all_1.push(text("?"));
                                                }
                                                all_1
                                            })]),
                                        )
                                        .await?,
                                )
                                .await?,
                                &text(")"),
                            )
                            .await?,
                            call(world, "builtins:list", Args::new([ids.clone()])).await?,
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.messages_sql:coerce_epoch",
            Args::new([if row.is_none() {
                Val::None
            } else {
                item(world, &row, &Val::Int(0)).await?
            }])
            .with("field", text("message timestamp")),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_unstamped_summary`
fn unstamped_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&msg, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&msg, "get", Args::new([text("_compressed_summary")]))
                            .await?]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            call(
                                world,
                                "persistence.sqlite.conversation._store.messages_sql:coerce_epoch",
                                Args::new([world
                                    .call(&msg, "get", Args::new([text("timestamp")]))
                                    .await?])
                                .with("field", text("message timestamp")),
                            )
                            .await?
                            .is_none(),
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_summary_timestamp`
fn summary_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let following_ts = locals.take("following_ts");
        let last_summarised_ts = locals.take("last_summarised_ts");
        let offset = locals.take("offset");
        let preceding_ts = locals.take("preceding_ts");
        let floors = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([last_summarised_ts.clone(), preceding_ts.clone()]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let ts = thing_3;
                if !(!ts.is_none()
                    && (following_ts.is_none()
                        || (ordered(world, &ts, &following_ts, std::cmp::Ordering::is_le).await?)))
                {
                    continue;
                }
                all_1.push(ts.clone());
            }
            all_1
        });
        if following_ts.is_none() {
            return call(
                world,
                "builtins:max",
                Args::new([floors.clone()]).with("default", Val::None),
            )
            .await;
        }
        call(world, "builtins:max", Args::new([list({ let mut all_4 = Vec::new();
all_4.push(op(world, Op::Sub, &following_ts, &op(world, Op::Mul, &offset, &world.look_up("persistence.sqlite.conversation._store.messages_sql:_TIMESTAMP_EPS").await?).await?).await?);
all_4.extend(world.items(&floors).await?);
all_4 })])).await
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_stamp_compaction_summary_timestamps`
fn stamp_compaction_summary_timestamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let last_summarised_ts = locals.take("last_summarised_ts");
        let cloned_after_ts = locals.take("cloned_after_ts");
        if !world.is_true(&messages).await? {
            return Ok(Val::None);
        }
        let following = op(
            world,
            Op::Mul,
            &list(vec![Val::None]),
            &call(world, "builtins:len", Args::new([messages.clone()])).await?,
        )
        .await?;
        let mut next_ts = Val::None;
        let mut i = Val::None;
        let mut ts = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([messages.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    Val::Int(-1),
                    Val::Int(-1),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            i = thing_2;
            let msg = item(world, &messages, &i).await?;
            if world
                .is_instance(&msg, &world.name("builtins:dict")?)
                .await?
            {
                ts = call(
                    world,
                    "persistence.sqlite.conversation._store.messages_sql:coerce_epoch",
                    Args::new([world
                        .call(&msg, "get", Args::new([text("timestamp")]))
                        .await?])
                    .with("field", text("message timestamp")),
                )
                .await?;
                if !ts.is_none() {
                    next_ts = ts.clone();
                }
            }
            put_item(world, &following, &i, next_ts.clone()).await?;
        }
        i = Val::Int(0);
        let n_messages = call(world, "builtins:len", Args::new([messages.clone()])).await?;
        let mut preceding_ts = Val::None;
        let mut k = Val::None;
        let mut idx = Val::None;
        let mut stamped = Val::None;
        while ordered(world, &i, &n_messages, std::cmp::Ordering::is_lt).await? {
            if !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.messages_sql:_unstamped_summary",
                        Args::new([item(world, &messages, &i).await?]),
                    )
                    .await?,
                )
                .await?)
            {
                if world
                    .is_instance(
                        &item(world, &messages, &i).await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
                {
                    ts = call(
                        world,
                        "persistence.sqlite.conversation._store.messages_sql:coerce_epoch",
                        Args::new([world
                            .call(
                                &item(world, &messages, &i).await?,
                                "get",
                                Args::new([text("timestamp")]),
                            )
                            .await?])
                        .with("field", text("message timestamp")),
                    )
                    .await?;
                    preceding_ts = if !ts.is_none() {
                        ts.clone()
                    } else {
                        preceding_ts.clone()
                    };
                }
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
                continue;
            }
            let mut run_end = op(world, Op::Add, &i, &Val::Int(1)).await?;
            while (ordered(world, &run_end, &n_messages, std::cmp::Ordering::is_lt).await?) && world.is_true(&call(world, "persistence.sqlite.conversation._store.messages_sql:_unstamped_summary", Args::new([item(world, &messages, &run_end).await?])).await?).await? {
run_end = change(world, Op::Add, &run_end, &Val::Int(1)).await?;
}
            let mut following_ts = item(
                world,
                &following,
                &op(world, Op::Sub, &run_end, &Val::Int(1)).await?,
            )
            .await?;
            if !cloned_after_ts.is_none() {
                following_ts = if following_ts.is_none() {
                    cloned_after_ts.clone()
                } else {
                    call(
                        world,
                        "builtins:min",
                        Args::new([following_ts.clone(), cloned_after_ts.clone()]),
                    )
                    .await?
                };
            }
            let count = op(world, Op::Sub, &run_end, &i).await?;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([call(
                        world,
                        "builtins:range",
                        Args::new([i.clone(), run_end.clone()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                k = part_5;
                idx = part_6;
                stamped = call(
                    world,
                    "persistence.sqlite.conversation._store.messages_sql:_summary_timestamp",
                    Args::new([following_ts.clone(), last_summarised_ts.clone()])
                        .with("offset", op(world, Op::Sub, &count, &k).await?)
                        .with("preceding_ts", preceding_ts.clone()),
                )
                .await?;
                if !stamped.is_none() {
                    let new_7 = stamped.clone();
                    put_item(
                        world,
                        &item(world, &messages, &idx).await?,
                        &text("timestamp"),
                        new_7,
                    )
                    .await?;
                }
            }
            i = run_end.clone();
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_parse_tool_calls`
fn parse_tool_calls(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_calls = locals.take("tool_calls");
        if !(world
            .is_instance(&tool_calls, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(tool_calls.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "json:loads", Args::new([tool_calls.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("json:JSONDecodeError").await?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_tool_calls_count`
fn tool_calls_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tool_calls = locals.take("tool_calls");
        Ok(if tool_calls.is_none() {
            Val::Int(0)
        } else {
            if world
                .is_instance(&tool_calls, &world.name("builtins:list")?)
                .await?
            {
                call(world, "builtins:len", Args::new([tool_calls.clone()])).await?
            } else {
                Val::Int(1)
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_tool_calls_len`
fn tool_calls_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let scalar = locals.take("scalar");
        let parsed = call(
            world,
            "persistence.sqlite.conversation._store.messages_sql:_parse_tool_calls",
            Args::new([raw.clone()]),
        )
        .await?;
        Ok(
            if world
                .is_instance(&parsed, &world.name("builtins:list")?)
                .await?
            {
                call(world, "builtins:len", Args::new([parsed.clone()])).await?
            } else {
                if world.is_true(&parsed).await? {
                    scalar.clone()
                } else {
                    Val::Int(0)
                }
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_scrub_surrogates`
fn scrub_surrogates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                call(
                    world,
                    "persistence.sqlite.conversation._store.messages_sql:_sanitize_surrogates",
                    Args::new([value.clone()]),
                )
                .await?
            } else {
                value.clone()
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.messages_sql:_stale_holder`
fn stale_holder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let now = locals.take("now");
        let holder_process_is_dead = world
            .look_up("process_identity:holder_process_is_dead")
            .await?;
        Ok({
            let first_1 = Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &row, &text("expires_at")).await?]),
                    )
                    .await?,
                    &now,
                    std::cmp::Ordering::is_le,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &holder_process_is_dead,
                        "__call__",
                        Args::new([item(world, &row, &text("holder")).await?]),
                    )
                    .await?
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_lineage_rows_sql",
        lineage_rows_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_coerce_timestamp",
        coerce_timestamp
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_max_active_timestamp",
        max_active_timestamp
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_min_timestamp",
        min_timestamp
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_unstamped_summary",
        unstamped_summary
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_summary_timestamp",
        summary_timestamp
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_stamp_compaction_summary_timestamps",
        stamp_compaction_summary_timestamps
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_parse_tool_calls",
        parse_tool_calls
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_tool_calls_count",
        tool_calls_count
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_tool_calls_len",
        tool_calls_len
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_scrub_surrogates",
        scrub_surrogates
    ),
    code!(
        "persistence.sqlite.conversation._store.messages_sql:_stale_holder",
        stale_holder
    ),
];
