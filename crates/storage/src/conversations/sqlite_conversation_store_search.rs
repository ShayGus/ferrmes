//! `persistence.sqlite.conversation._store.search` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.search:_BackfillProgress.info`
fn backfill_progress_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&this, "indexed").await?,
                world.get(&this, "total").await?,
            ]),
        )
        .await?;
        let done = part_1;
        let total = part_2;
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("phase"), world.get(&this, "phase").await?);
            new_3.put(
                text("percent"),
                if world.is_true(&total).await? {
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            Val::Int(100),
                            op(
                                world,
                                Op::Floor,
                                &op(world, Op::Mul, &Val::Int(100), &done).await?,
                                &total,
                            )
                            .await?,
                        ]),
                    )
                    .await?
                } else {
                    Val::Int(100)
                },
            );
            new_3.put(
                text("indexed"),
                call(
                    world,
                    "builtins:min",
                    Args::new([done.clone(), total.clone()]),
                )
                .await?,
            );
            new_3.put(text("total"), total.clone());
            new_3.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.search:_search_slow_ms`
fn search_slow_ms(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = call(
            world,
            "persistence.sqlite.conversation._store.search:routed_sessions_setting",
            Args::new([text("search_slow_ms"), text("HERMES_SEARCH_SLOW_MS")]),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                if value.is_none()
                    || (equal(
                        world,
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([value.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        &text(""),
                    )
                    .await?)
                {
                    Val::Float(1000.0)
                } else {
                    call(world, "builtins:float", Args::new([value.clone()])).await?
                },
            ));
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
                    return Ok(Flow::Return(Val::Float(1000.0)));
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

/// `persistence.sqlite.conversation._store.search:_is_cjk`
fn is_cjk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cp = locals.take("cp");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.search:_CJK_RANGES")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let lo = part_5;
                let hi = part_6;
                if 'compare: {
                    let side_9 = lo.clone();
                    let side_7 = cp.clone();
                    if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_8 = hi.clone();
                    if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                } {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.search:_non_operator_tokens`
fn non_operator_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_query = locals.take("raw_query");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&raw_query, "split", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let t = thing_3;
                if !(!contains(
                    world,
                    &world
                        .look_up("persistence.sqlite.conversation._store.search:_FTS_OPERATORS")
                        .await?,
                    &world.call(&t, "upper", Args::default()).await?,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(t.clone());
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.search:_quote_fts_tokens`
fn quote_fts_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_query = locals.take("raw_query");
        world.call(&text(" "), "join", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&raw_query, "split", Args::default()).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let tok = thing_3;
all_1.push(if contains(world, &world.look_up("persistence.sqlite.conversation._store.search:_FTS_OPERATORS").await?, &world.call(&tok, "upper", Args::default()).await?).await? { tok.clone() } else { op(world, Op::Add, &op(world, Op::Add, &text("\""), &world.call(&tok, "replace", Args::new([text("\""), text("\"\"")])).await?).await?, &text("\"")).await? });
}
all_1 })])).await
    })
}

/// `persistence.sqlite.conversation._store.search:_like_params`
fn like_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let term = locals.take("term");
        op(
            world,
            Op::Mul,
            &list(vec![{
                let mut shown_1 = String::new();
                shown_1.push_str("%");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.search:_escape_like",
                        Args::new([term.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("%");
                Val::from(shown_1)
            }]),
            &Val::Int(3),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.search:_strip_cjk_wildcards`
fn strip_cjk_wildcards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_query = locals.take("raw_query");
        if !contains(world, &raw_query, &text("*")).await? {
            return Ok(raw_query.clone());
        }
        let stripped = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world.call(&raw_query, "split", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let token = thing_2;
            if contains(
                world,
                &world
                    .look_up("persistence.sqlite.conversation._store.search:_FTS_OPERATORS")
                    .await?,
                &world.call(&token, "upper", Args::default()).await?,
            )
            .await?
            {
                world
                    .call(&stripped, "append", Args::new([token.clone()]))
                    .await?;
            } else {
                world
                    .call(
                        &stripped,
                        "append",
                        Args::new([{
                            let first_3 =
                                world.call(&token, "rstrip", Args::new([text("*")])).await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                token.clone()
                            }
                        }]),
                    )
                    .await?;
            }
        }
        Ok({
            let first_4 = world
                .call(&text(" "), "join", Args::new([stripped.clone()]))
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                raw_query.clone()
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.search:_flatten_text`
fn flatten_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let decoded = locals.take("decoded");
        if world
            .is_instance(&decoded, &world.name("builtins:list")?)
            .await?
        {
            let parts = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &decoded).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let p = thing_3;
                    if !(world.is_instance(&p, &world.name("builtins:dict")?).await?
                        && (equal(
                            world,
                            &world.call(&p, "get", Args::new([text("type")])).await?,
                            &text("text"),
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(
                        world
                            .call(&p, "get", Args::new([text("text"), text("")]))
                            .await?,
                    );
                }
                all_1
            });
            return Ok({
                let first_4 = world
                    .call(
                        &world
                            .call(
                                &text(" "),
                                "join",
                                Args::new([list({
                                    let mut all_5 = Vec::new();
                                    let mut each_6 = Each::of(world, &parts).await?;
                                    while let Some(thing_7) = each_6.next(world).await? {
                                        let t = thing_7;
                                        if !world.is_true(&t).await? {
                                            continue;
                                        }
                                        all_5.push(t.clone());
                                    }
                                    all_5
                                })]),
                            )
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("[multimodal content]")
                }
            });
        }
        Ok(
            if world
                .is_instance(&decoded, &world.name("builtins:str")?)
                .await?
            {
                decoded.clone()
            } else {
                text("")
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.search:_search_select_sql`
fn search_select_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let snippet_sql = locals.take("snippet_sql");
        let mut from_sql = locals.take("from_sql");
        let where_ = locals.take("where");
        let mut order_by = locals.take("order_by");
        let limit_sql = locals.take("limit_sql");
        let conn = locals.take("conn");
        let mut tail = world
            .look_up("persistence.sqlite.conversation._store.search:_SEARCH_SELECT_TAIL")
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.search:_displayed",
                    Args::new([where_.clone()]),
                )
                .await?,
            )
            .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.search:search_timestamp_sql",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?;
            let stamp = part_1;
            let join = part_2;
            from_sql = change(world, Op::Add, &from_sql, &join).await?;
            tail = world
                .call(
                    &tail,
                    "replace",
                    Args::new([text("m.timestamp"), {
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &stamp, ' ', "").await?;
                        shown_3.push_str(" AS timestamp");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            order_by = world
                .call(
                    &order_by,
                    "replace",
                    Args::new([text("m.timestamp"), text("timestamp")]),
                )
                .await?;
        }
        Ok({
            let mut shown_4 = String::new();
            shown_4
                .push_str("\n            SELECT m.id, m.session_id, m.role,\n                   ");
            shown_4 += &shown(world, &snippet_sql, ' ', "").await?;
            shown_4.push_str(",\n                   ");
            shown_4 += &shown(world, &tail, ' ', "").await?;
            shown_4.push_str("\n            FROM ");
            shown_4 += &shown(world, &from_sql, ' ', "").await?;
            shown_4.push_str(
                "\n            JOIN sessions s ON s.id = m.session_id\n            WHERE ",
            );
            shown_4 += &shown(
                world,
                &world
                    .call(&text(" AND "), "join", Args::new([where_.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_4.push_str("\n            ");
            shown_4 += &shown(world, &order_by, ' ', "").await?;
            shown_4.push_str("\n            ");
            shown_4 += &shown(world, &limit_sql, ' ', "").await?;
            shown_4.push_str("\n        ");
            Val::from(shown_4)
        })
    })
}

/// `persistence.sqlite.conversation._store.search:_displayed`
fn displayed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let where_ = locals.take("where");
        Ok(Val::Bool(
            contains(world, &where_, &text("(m.active = 1 OR m.compacted = 1)")).await?,
        ))
    })
}

/// `persistence.sqlite.conversation._store.search:_search_filter_clauses`
fn search_filter_clauses(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let where_ = locals.take("where");
        let params = locals.take("params");
        let include_inactive = locals.take("include_inactive");
        let source_filter = locals.take("source_filter");
        let exclude_sources = locals.take("exclude_sources");
        let role_filter = locals.take("role_filter");
        let after_ts = locals.take("after_ts");
        let before_ts = locals.take("before_ts");
        let session_ids = locals.take("session_ids");
        let compacted_in_session = locals.take("compacted_in_session");
        if !compacted_in_session.is_none() {
            world.call(&where_, "append", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("m.session_id = ? AND (m.compacted = 1 OR ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.search:SUPERSEDED_ORIGINAL_SQL").await?, ' ', "").await?;
shown_1.push_str(")");
Val::from(shown_1) }])).await?;
            world
                .call(&params, "append", Args::new([compacted_in_session.clone()]))
                .await?;
        } else if !world.is_true(&include_inactive).await? {
            world
                .call(
                    &where_,
                    "append",
                    Args::new([text("(m.active = 1 OR m.compacted = 1)")]),
                )
                .await?;
        }
        world
            .call(
                &where_,
                "append",
                Args::new([text("COALESCE(m.display_kind, '') <> 'hidden'")]),
            )
            .await?;
        if !source_filter.is_none() {
            world
                .call(
                    &where_,
                    "append",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("s.source IN (");
                        shown_2 += &shown(
                            world,
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([list({
                                        let mut all_3 = Vec::new();
                                        let mut each_4 = Each::of(world, &source_filter).await?;
                                        while let Some(thing_5) = each_4.next(world).await? {
                                            let _unused = thing_5;
                                            all_3.push(text("?"));
                                        }
                                        all_3
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(")");
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            world
                .call(&params, "extend", Args::new([source_filter.clone()]))
                .await?;
        }
        if !exclude_sources.is_none() {
            world
                .call(
                    &where_,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("s.source NOT IN (");
                        shown_6 += &shown(
                            world,
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([list({
                                        let mut all_7 = Vec::new();
                                        let mut each_8 = Each::of(world, &exclude_sources).await?;
                                        while let Some(thing_9) = each_8.next(world).await? {
                                            let _unused = thing_9;
                                            all_7.push(text("?"));
                                        }
                                        all_7
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(")");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            world
                .call(&params, "extend", Args::new([exclude_sources.clone()]))
                .await?;
        }
        if world.is_true(&role_filter).await? {
            world
                .call(
                    &where_,
                    "append",
                    Args::new([{
                        let mut shown_10 = String::new();
                        shown_10.push_str("m.role IN (");
                        shown_10 += &shown(
                            world,
                            &world
                                .call(
                                    &text(","),
                                    "join",
                                    Args::new([list({
                                        let mut all_11 = Vec::new();
                                        let mut each_12 = Each::of(world, &role_filter).await?;
                                        while let Some(thing_13) = each_12.next(world).await? {
                                            let _unused = thing_13;
                                            all_11.push(text("?"));
                                        }
                                        all_11
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_10.push_str(")");
                        Val::from(shown_10)
                    }]),
                )
                .await?;
            world
                .call(&params, "extend", Args::new([role_filter.clone()]))
                .await?;
        }
        if !after_ts.is_none() {
            world
                .call(&where_, "append", Args::new([text("s.started_at >= ?")]))
                .await?;
            world
                .call(
                    &params,
                    "append",
                    Args::new([call(world, "builtins:int", Args::new([after_ts.clone()])).await?]),
                )
                .await?;
        }
        if !before_ts.is_none() {
            world
                .call(&where_, "append", Args::new([text("s.started_at < ?")]))
                .await?;
            world
                .call(
                    &params,
                    "append",
                    Args::new([call(world, "builtins:int", Args::new([before_ts.clone()])).await?]),
                )
                .await?;
        }
        if !session_ids.is_none() {
            world
                .call(
                    &where_,
                    "append",
                    Args::new([{
                        let mut shown_14 = String::new();
                        shown_14.push_str("m.session_id IN (");
                        shown_14 += &shown(
                            world,
                            &{
                                let first_15 = world
                                    .call(
                                        &text(","),
                                        "join",
                                        Args::new([list({
                                            let mut all_16 = Vec::new();
                                            let mut each_17 = Each::of(world, &session_ids).await?;
                                            while let Some(thing_18) = each_17.next(world).await? {
                                                let _unused = thing_18;
                                                all_16.push(text("?"));
                                            }
                                            all_16
                                        })]),
                                    )
                                    .await?;
                                if world.is_true(&first_15).await? {
                                    first_15
                                } else {
                                    text("NULL")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_14.push_str(")");
                        Val::from(shown_14)
                    }]),
                )
                .await?;
            world
                .call(&params, "extend", Args::new([session_ids.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.search:_search_message_fields`
fn search_message_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = locals.take("fields");
        if fields.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(&fields, &world.name("builtins:str")?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([text(
                        "search fields must be a collection of field names, not a string",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let requested = call(world, "builtins:set", Args::new([fields.clone()])).await?;
        let unknown_ = world.call(&requested, "difference", Args::new([world.look_up("persistence.sqlite.conversation._store.search:_SEARCH_MESSAGE_RESULT_FIELDS").await?])).await?;
        if world.is_true(&unknown_).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown search result field(s): ");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([call(
                                        world,
                                        "builtins:sorted",
                                        Args::new([unknown_.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        call(world, "builtins:tuple", Args::new([list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.search:_SEARCH_MESSAGE_RESULT_FIELDS").await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let field = thing_4;
if !(contains(world, &requested, &field).await?) { continue; }
all_2.push(field.clone());
}
all_2 })])).await
    })
}

/// `persistence.sqlite.conversation._store.search:fts_rebuild_status`
fn fts_rebuild_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let rows = world
            .call(
                &holder,
                "_read_all",
                Args::new([
                    text("SELECT key, value FROM state_meta WHERE key IN (?, ?)"),
                    Val::tuple([text("fts_rebuild_high_water"), text("fts_rebuild_progress")]),
                ]),
            )
            .await?;
        let meta = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &rows).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                new_1.put(
                    item(world, &r, &text("key")).await?,
                    item(world, &r, &text("value")).await?,
                );
            }
            new_1.done()
        };
        let high_water = world
            .call(&meta, "get", Args::new([text("fts_rebuild_high_water")]))
            .await?;
        if high_water.is_none()
            || (ordered(
                world,
                &call(world, "builtins:int", Args::new([high_water.clone()])).await?,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:int", Args::new([high_water.clone()])).await?,
                call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_4 = world
                            .call(&meta, "get", Args::new([text("fts_rebuild_progress")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
            ]),
        )
        .await?;
        let total = part_5;
        let progress = part_6;
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("pending"), Val::Bool(true));
            new_7.put(text("total"), total.clone());
            new_7.put(text("indexed"), progress.clone());
            new_7.put(
                text("percent"),
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        Val::Int(100),
                        call(
                            world,
                            "builtins:int",
                            Args::new([op(
                                world,
                                Op::Div,
                                &op(world, Op::Mul, &Val::Int(100), &progress).await?,
                                &total,
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            );
            new_7.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.search:_backfill_progress`
fn backfill_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let phase = locals.take("phase");
        let st = call(
            world,
            "persistence.sqlite.conversation._store.search:fts_rebuild_status",
            Args::new([holder.clone()]),
        )
        .await?;
        if st.is_none() {
            return Ok(Val::None);
        }
        let mut total = Val::None;
        let mut done = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let [part_4, part_5] = unpack(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT COUNT(*), COALESCE(SUM(id <= ?), 0) FROM messages WHERE +id <= ?"), Val::tuple([item(world, &st, &text("indexed")).await?, item(world, &st, &text("total")).await?])])).await?, "fetchone", Args::default()).await?).await?;
total = part_4;
done = part_5;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "persistence.sqlite.conversation._store.search:_BackfillProgress",
            Args::default()
                .with("phase", phase.clone())
                .with(
                    "total",
                    call(world, "builtins:int", Args::new([total.clone()])).await?,
                )
                .with(
                    "indexed",
                    call(world, "builtins:int", Args::new([done.clone()])).await?,
                ),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.search:get_anchored_view`
fn get_anchored_view(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        let around_message_id = locals.take("around_message_id");
        let window = locals.take("window");
        let bookend = locals.shared("bookend");
        let keep_roles = locals.take("keep_roles");
        bookend.set(
            call(
                world,
                "builtins:max",
                Args::new([bookend.get(), Val::Int(0)]),
            )
            .await?,
        );
        let primitive = call(
            world,
            "persistence.sqlite.conversation._store.search:get_messages_around",
            Args::new([holder.get(), session_id.get(), around_message_id.clone()])
                .with("window", window.clone()),
        )
        .await?;
        let window_rows = item(world, &primitive, &text("window")).await?;
        if !world.is_true(&window_rows).await? {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("window"), list(vec![]));
                new_1.put(text("messages_before"), Val::Int(0));
                new_1.put(text("messages_after"), Val::Int(0));
                new_1.put(text("bookend_start"), list(vec![]));
                new_1.put(text("bookend_end"), list(vec![]));
                new_1.done()
            });
        }
        let mut filtered_window = window_rows.clone();
        if !keep_roles.is_none() {
            let keep_set = call(world, "builtins:set", Args::new([keep_roles.clone()])).await?;
            filtered_window = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &window_rows).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let m = thing_4;
                    if !((equal(
                        world,
                        &world.call(&m, "get", Args::new([text("id")])).await?,
                        &around_message_id,
                    )
                    .await?)
                        || (contains(
                            world,
                            &keep_set,
                            &world.call(&m, "get", Args::new([text("role")])).await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_2.push(m.clone());
                }
                all_2
            });
        }
        let mut bookend_start_rows = list(vec![]);
        let mut bookend_end_rows = list(vec![]);
        if ordered(
            world,
            &bookend.get(),
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let role_clause = Shared::of(if keep_roles.is_none() {
                text("")
            } else {
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str(" AND role IN (");
                    shown_5 += &shown(
                        world,
                        &world
                            .call(
                                &text(","),
                                "join",
                                Args::new([list({
                                    let mut all_6 = Vec::new();
                                    let mut each_7 = Each::of(world, &keep_roles).await?;
                                    while let Some(thing_8) = each_7.next(world).await? {
                                        let _unused = thing_8;
                                        all_6.push(text("?"));
                                    }
                                    all_6
                                })]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_5.push_str(")");
                    Val::from(shown_5)
                }
            });
            let role_params = Shared::of(if keep_roles.is_none() {
                list(vec![])
            } else {
                call(world, "builtins:list", Args::new([keep_roles.clone()])).await?
            });
            let scope_9 = world
                .call(&holder.get(), "_read_ctx", Args::default())
                .await?;
            let entered_11 = enter(world, &scope_9).await?;
            let done_10 = block(async {
let conn = Shared::of(entered_11);
let bookend_2 = world.closure("persistence.sqlite.conversation._store.search:get_anchored_view.<locals>._bookend", &[], get_anchored_view_bookend, vec![Param { name: "op", kind: "", default: None }, Param { name: "boundary_id", kind: "", default: None }, Param { name: "order", kind: "", default: None }], &[("bookend", &bookend), ("conn", &conn), ("role_clause", &role_clause), ("role_params", &role_params), ("session_id", &session_id)]);
bookend_start_rows = world.call(&bookend_2, "__call__", Args::new([text("<"), item(world, &item(world, &window_rows, &Val::Int(0)).await?, &text("id")).await?, text("ASC")])).await?;
bookend_end_rows = call(world, "builtins:list", Args::new([call(world, "builtins:reversed", Args::new([world.call(&bookend_2, "__call__", Args::new([text(">"), item(world, &item(world, &window_rows, &Val::Int(-1)).await?, &text("id")).await?, text("DESC")])).await?])).await?])).await?;
Ok(Flow::Next)
}).await;
            leave(world, &scope_9, done_10).await?;
        }
        let hydrate = world.closure(
            "persistence.sqlite.conversation._store.search:get_anchored_view.<locals>._hydrate",
            &[],
            get_anchored_view_hydrate,
            vec![Param {
                name: "row",
                kind: "",
                default: None,
            }],
            &[("holder", &holder)],
        );
        Ok({
            let new_12 = NewDict::default();
            new_12.put(text("window"), filtered_window.clone());
            new_12.put(
                text("messages_before"),
                item(world, &primitive, &text("messages_before")).await?,
            );
            new_12.put(
                text("messages_after"),
                item(world, &primitive, &text("messages_after")).await?,
            );
            new_12.put(
                text("bookend_start"),
                list({
                    let mut all_13 = Vec::new();
                    let mut each_14 = Each::of(world, &bookend_start_rows).await?;
                    while let Some(thing_15) = each_14.next(world).await? {
                        let r = thing_15;
                        all_13.push(
                            world
                                .call(&hydrate, "__call__", Args::new([r.clone()]))
                                .await?,
                        );
                    }
                    all_13
                }),
            );
            new_12.put(
                text("bookend_end"),
                list({
                    let mut all_16 = Vec::new();
                    let mut each_17 = Each::of(world, &bookend_end_rows).await?;
                    while let Some(thing_18) = each_17.next(world).await? {
                        let r = thing_18;
                        all_16.push(
                            world
                                .call(&hydrate, "__call__", Args::new([r.clone()]))
                                .await?,
                        );
                    }
                    all_16
                }),
            );
            new_12.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.search:get_anchored_view.<locals>._bookend`
fn get_anchored_view_bookend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let op_ = locals.take("op");
        let boundary_id = locals.take("boundary_id");
        let order = locals.take("order");
        let bookend = locals.shared("bookend");
        let conn = locals.shared("conn");
        let role_clause = locals.shared("role_clause");
        let role_params = locals.shared("role_params");
        let session_id = locals.shared("session_id");
        world
            .call(
                &world
                    .call(
                        &conn.get(),
                        "execute",
                        Args::new([
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str(
                                    "SELECT * FROM messages WHERE session_id = ? AND id ",
                                );
                                shown_1 += &shown(world, &op_, ' ', "").await?;
                                shown_1.push_str(" ?");
                                shown_1 += &shown(world, &role_clause.get(), ' ', "").await?;
                                shown_1.push_str(" AND length(content) > 0 ORDER BY id ");
                                shown_1 += &shown(world, &order, ' ', "").await?;
                                shown_1.push_str(" LIMIT ?");
                                Val::from(shown_1)
                            },
                            Val::tuple({
                                let mut all_2 = Vec::new();
                                all_2.push(session_id.get());
                                all_2.push(boundary_id.clone());
                                all_2.extend(world.items(&role_params.get()).await?);
                                all_2.push(bookend.get());
                                all_2
                            }),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.search:get_anchored_view.<locals>._hydrate`
fn get_anchored_view_hydrate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let holder = locals.shared("holder");
        call(
            world,
            "persistence.sqlite.conversation._store.search:_row_to_message_dict",
            Args::new([holder.get(), row.clone()])
                .with("warn_context", text("get_anchored_view"))
                .with("summary_flag", Val::Bool(false)),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.search:_sanitize_fts5_query`
fn sanitize_fts5_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut query = locals.take("query");
        query = item(
            world,
            &query,
            &slice(
                world,
                Val::None,
                world
                    .look_up("persistence.sqlite.conversation._store.search:MAX_FTS5_QUERY_CHARS")
                    .await?,
                Val::None,
            )
            .await?,
        )
        .await?;
        let quoted_parts = Shared::of(list(vec![]));
        let hold = world.closure(
            "persistence.sqlite.conversation._store.search:_sanitize_fts5_query.<locals>._hold",
            &[],
            sanitize_fts5_query_hold,
            vec![Param {
                name: "m",
                kind: "",
                default: None,
            }],
            &[("_quoted_parts", &quoted_parts)],
        );
        let mut sanitized = world
            .call(
                &world
                    .call(
                        &world
                            .look_up(
                                "persistence.sqlite.conversation._store.search:_QUOTED_PHRASE_RE",
                            )
                            .await?,
                        "sub",
                        Args::new([hold.clone(), query.clone()]),
                    )
                    .await?,
                "replace",
                Args::new([text("\""), text(" ")]),
            )
            .await?;
        sanitized = world
            .call(
                &world
                    .look_up("persistence.sqlite.conversation._store.search:_FTS5_SPECIAL_RE")
                    .await?,
                "sub",
                Args::new([text(" "), sanitized.clone()]),
            )
            .await?;
        if (contains(world, &sanitized, &text("%")).await?)
            && !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.search:_contains_cjk",
                        Args::new([sanitized.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            sanitized = world
                .call(&sanitized, "replace", Args::new([text("%"), text(" ")]))
                .await?;
        }
        sanitized = call(
            world,
            "re:sub",
            Args::new([text("\\*+"), text("*"), sanitized.clone()]),
        )
        .await?;
        sanitized = call(
            world,
            "re:sub",
            Args::new([text("(^|\\s)\\*"), text("\\1"), sanitized.clone()]),
        )
        .await?;
        sanitized = call(
            world,
            "re:sub",
            Args::new([
                text("(?i)^(AND|OR|NOT)\\b\\s*"),
                text(""),
                world.call(&sanitized, "strip", Args::default()).await?,
            ]),
        )
        .await?;
        sanitized = call(
            world,
            "re:sub",
            Args::new([
                text("(?i)\\s+(AND|OR|NOT)\\s*$"),
                text(""),
                world.call(&sanitized, "strip", Args::default()).await?,
            ]),
        )
        .await?;
        sanitized = call(
            world,
            "re:sub",
            Args::new([
                text("\\b(\\w+(?:[._-]\\w+)+)\\b"),
                text("\"\\1\""),
                sanitized.clone(),
            ]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([quoted_parts.get()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let quoted = part_4;
            sanitized = world
                .call(
                    &sanitized,
                    "replace",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("\u{0}Q");
                            shown_5 += &shown(world, &i, ' ', "").await?;
                            shown_5.push_str("\u{0}");
                            Val::from(shown_5)
                        },
                        quoted.clone(),
                    ]),
                )
                .await?;
        }
        world.call(&sanitized, "strip", Args::default()).await
    })
}

/// `persistence.sqlite.conversation._store.search:_sanitize_fts5_query.<locals>._hold`
fn sanitize_fts5_query_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let quoted_parts = locals.shared("_quoted_parts");
        world
            .call(
                &quoted_parts.get(),
                "append",
                Args::new([world.call(&m, "group", Args::new([Val::Int(0)])).await?]),
            )
            .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("\u{0}Q");
            shown_1 += &shown(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([quoted_parts.get()])).await?,
                    &Val::Int(1),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("\u{0}");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.conversation._store.search:_contains_cjk`
fn contains_cjk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &text_).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let ch = thing_4;
                if world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.search:_is_cjk",
                            Args::new(
                                [call(world, "builtins:ord", Args::new([ch.clone()])).await?],
                            ),
                        )
                        .await?,
                    )
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.search:_count_cjk`
fn count_cjk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &text_).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let ch = thing_3;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite.conversation._store.search:_is_cjk",
                                Args::new([
                                    call(world, "builtins:ord", Args::new([ch.clone()])).await?
                                ]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(Val::Int(1));
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.search:_or_relaxed_query`
fn or_relaxed_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let query = locals.take("query");
        let units = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation._store.search:_LIKE_TOKEN_RE")
                        .await?,
                    "findall",
                    Args::new([query.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let raw_token = thing_2;
            let upper = world.call(&raw_token, "upper", Args::default()).await?;
            if contains(
                world,
                &set(world, vec![text("OR"), text("NOT")]).await?,
                &upper,
            )
            .await?
            {
                return Ok(Val::None);
            }
            if !equal(world, &upper, &text("AND")).await? {
                world
                    .call(&units, "append", Args::new([raw_token.clone()]))
                    .await?;
            }
        }
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([units.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                world
                    .call(&text(" OR "), "join", Args::new([units.clone()]))
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.search:_trigram_eligible_tokens`
fn trigram_eligible_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let query = locals.take("query");
        let tokens = call(
            world,
            "persistence.sqlite.conversation._store.search:_non_operator_tokens",
            Args::new([world
                .call(
                    &world.call(&query, "strip", Args::new([text("\"")])).await?,
                    "strip",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        Ok({
            let first_5 = call(world, "builtins:bool", Args::new([tokens.clone()])).await?;
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = true;
                    let mut each_3 = Each::of(world, &tokens).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let t = thing_4;
                        if !(ordered(
                            world,
                            &call(world, "builtins:len", Args::new([t.clone()])).await?,
                            &Val::Int(3),
                            std::cmp::Ordering::is_ge,
                        )
                        .await?)
                        {
                            found_1 = false;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `persistence.sqlite.conversation._store.search:_has_short_cjk_token`
fn has_short_cjk_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_query = locals.take("raw_query");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.search:_non_operator_tokens",
                    Args::new([raw_query.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let t = thing_4;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.search:_contains_cjk",
                            Args::new([t.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                if ordered(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.search:_count_cjk",
                        Args::new([t.clone()]),
                    )
                    .await?,
                    &Val::Int(3),
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.search:_trigram_route_ok`
fn trigram_route_ok(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let raw_query = locals.take("raw_query");
        Ok({
            let first_2 = Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.search:_count_cjk",
                        Args::new([raw_query.clone()]),
                    )
                    .await?,
                    &Val::Int(3),
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(!(world.is_true(&call(world, "persistence.sqlite.conversation._store.search:_has_short_cjk_token", Args::new([raw_query.clone()])).await?).await?));
                    if world.is_true(&first_1).await? {
                        world.get(&holder, "_trigram_available").await?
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

/// `persistence.sqlite.conversation._store.search:_describe_search_path`
fn describe_search_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let query = locals.take("query");
        let mut done_1 = block(async {
            if world
                .is_true(&world.get(&holder, "_fts_stale").await?)
                .await?
            {
                return Ok(Flow::Return(text("like_scan_fts_stale")));
            }
            let sanitized = call(
                world,
                "persistence.sqlite.conversation._store.search:_sanitize_fts5_query",
                Args::new([{
                    let first_2 = query.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            if !world.is_true(&sanitized).await? {
                return Ok(Flow::Return(text("empty")));
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.search:_contains_cjk",
                        Args::new([sanitized.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(text("fts5")));
            }
            let raw = world
                .call(
                    &world
                        .call(&sanitized, "strip", Args::new([text("\"")]))
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(
                if world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.search:_trigram_route_ok",
                            Args::new([holder.clone(), raw.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    text("trigram")
                } else {
                    text("like_scan")
                },
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("unknown")));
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

/// `persistence.sqlite.conversation._store.search:_fts_match_sql`
fn fts_match_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let table = locals.take("table");
        let match_query = locals.take("match_query");
        let order_by_sql = locals.take("order_by_sql");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let conn = locals.take("conn");
        let filters = locals.take("filters");
        let where_ = list(vec![{
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &table, ' ', "").await?;
            shown_1.push_str(" MATCH ?");
            Val::from(shown_1)
        }]);
        let params = list(vec![match_query.clone()]);
        call(
            world,
            "persistence.sqlite.conversation._store.search:_search_filter_clauses",
            Args::new([where_.clone(), params.clone()])
                .all_named(&filters, world)
                .await?,
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.search:_displayed",
                    Args::new([where_.clone()]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &where_,
                    "append",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation._store.search:search_representative_sql",
                        Args::new([conn.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &params,
                "extend",
                Args::new([list(vec![limit.clone(), offset.clone()])]),
            )
            .await?;
        let sql = call(
            world,
            "persistence.sqlite.conversation._store.search:_search_select_sql",
            Args::new([
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("snippet(");
                    shown_2 += &shown(world, &table, ' ', "").await?;
                    shown_2.push_str(", -1, '>>>', '<<<', '...', 40) AS snippet");
                    Val::from(shown_2)
                },
                {
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &table, ' ', "").await?;
                    shown_3.push_str("\n            JOIN messages m ON m.id = ");
                    shown_3 += &shown(world, &table, ' ', "").await?;
                    shown_3.push_str(".rowid");
                    Val::from(shown_3)
                },
                where_.clone(),
                order_by_sql.clone(),
                text("LIMIT ? OFFSET ?"),
                conn.clone(),
            ]),
        )
        .await?;
        Ok(Val::tuple([sql.clone(), params.clone()]))
    })
}

/// `persistence.sqlite.conversation._store.search:_RankProbeIoerr.__init__`
fn rank_probe_ioerr_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ioerr = locals.take("ioerr");
        let unattributed = locals.take("unattributed");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value(
                            "persistence.sqlite.conversation._store.search:_RankProbeIoerr",
                        ),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([call(world, "builtins:str", Args::new([ioerr.clone()])).await?]),
            )
            .await?;
        world
            .set(&this, "unattributed", unattributed.clone())
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.search:_attribute_ranked_corruption`
fn attribute_ranked_corruption(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let table = locals.take("table");
        let match_query = locals.take("match_query");
        let order_by_sql = locals.take("order_by_sql");
        let exc = locals.take("exc");
        if (!equal(
            world,
            &order_by_sql,
            &world
                .look_up("persistence.sqlite.conversation._store.search:_FTS_RANK_ORDER_BY")
                .await?,
        )
        .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([exc.clone(), text("sqlite_errorcode"), Val::None]),
                )
                .await?,
                &world.look_up("sqlite3:SQLITE_CORRUPT").await?,
            )
            .await?)
        {
            return Ok(exc.clone());
        }
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("SELECT bm25(");
                                shown_4 += &shown(world, &table, ' ', "").await?;
                                shown_4.push_str(") FROM ");
                                shown_4 += &shown(world, &table, ' ', "").await?;
                                shown_4.push_str(" WHERE ");
                                shown_4 += &shown(world, &table, ' ', "").await?;
                                shown_4.push_str(" MATCH ?");
                                Val::from(shown_4)
                            },
                            Val::tuple([match_query.clone()]),
                        ]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let _unused = thing_3;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                let probe_exc = Val::from(error_5.clone());
                done_1 = block(async {
if contains(world, &world.call(&call(world, "builtins:str", Args::new([probe_exc.clone()])).await?, "lower", Args::default()).await?, &world.look_up("persistence.sqlite.conversation._store.search:_DISK_IO_ERROR_MARKER").await?).await? {
return Err(raised_from(world, &call(world, "persistence.sqlite.conversation._store.search:_RankProbeIoerr", Args::new([probe_exc.clone(), exc.clone()])).await?, &probe_exc).await);
}
world.call(&world.look_up("persistence.sqlite.conversation._store.search:logger").await?, "debug", Args::new([text("%s rank-corruption probe could not run; keeping the original error"), table.clone()]).with("exc_info", error_5.clone())).await?;
Ok(Flow::Next)
}).await;
            } else if takes(
                world,
                &error_5,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let probe_exc = Val::from(error_5.clone());
                done_1 = block(async {
if world.is_true(&call(world, "persistence.sqlite.conversation._store.search:is_fts_scoped_corruption_error", Args::new([probe_exc.clone()])).await?).await? {
world.call(&world.look_up("persistence.sqlite.conversation._store.search:logger").await?, "warning", Args::new([text("%s ranked MATCH reported bare SQLITE_CORRUPT; the index alone reports %s, so this is index damage, not a corrupt state.db"), table.clone(), probe_exc.clone()])).await?;
return Ok(Flow::Return(probe_exc.clone()));
}
world.call(&world.look_up("persistence.sqlite.conversation._store.search:logger").await?, "debug", Args::new([text("%s rank-corruption probe failed another way; keeping the original error"), table.clone()]).with("exc_info", error_5.clone())).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(exc.clone())
    })
}

/// `persistence.sqlite.conversation._store.search:_fts_match_read`
fn fts_match_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let table = locals.shared("table");
        let match_query = locals.shared("match_query");
        let order_by_sql = locals.shared("order_by_sql");
        let kwargs = locals.shared("kwargs");
        let read = world.closure(
            "persistence.sqlite.conversation._store.search:_fts_match_read.<locals>.read",
            &[],
            fts_match_read_read,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("kwargs", &kwargs),
                ("match_query", &match_query),
                ("order_by_sql", &order_by_sql),
                ("table", &table),
            ],
        );
        if !equal(
            world,
            &order_by_sql.get(),
            &world
                .look_up("persistence.sqlite.conversation._store.search:_FTS_RANK_ORDER_BY")
                .await?,
        )
        .await?
        {
            return Ok(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&holder, "_read_retrying_ioerr", Args::new([read.clone()]))
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
                }
                all_1
            }));
        }
        let mut done_4 = block(async {
            return Ok(Flow::Return(list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.search:_in_one_read",
                        Args::new([holder.clone(), read.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let row = thing_7;
                    all_5.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
                }
                all_5
            })));
        })
        .await;
        if let Err(error_8) = &done_4 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &world
                    .look_up("persistence.sqlite.conversation._store.search:_RankProbeIoerr")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_8.clone());
                done_4 = block(async {
                    call(
                        world,
                        "persistence.sqlite.conversation._store.search:note_storage_error",
                        Args::new([
                            world.get(&holder, "db_path").await?,
                            world.get(&exc, "unattributed").await?,
                        ]),
                    )
                    .await?;
                    return Err(
                        raised_from(world, &world.get(&exc, "unattributed").await?, &exc).await,
                    );
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.search:_fts_match_read.<locals>.read`
fn fts_match_read_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let kwargs = locals.shared("kwargs");
        let match_query = locals.shared("match_query");
        let order_by_sql = locals.shared("order_by_sql");
        let table = locals.shared("table");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.search:_fts_match_sql",
                Args::new([table.get(), match_query.get(), order_by_sql.get()])
                    .with("conn", conn.clone())
                    .all_named(&kwargs.get(), world)
                    .await?,
            )
            .await?,
        )
        .await?;
        let sql = part_1;
        let params = part_2;
        let mut done_3 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                            .await?,
                        "fetchall",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                done_3 = block(async {
                    return Err(error_4.clone());
                })
                .await;
            } else if takes(
                world,
                &error_4,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
let attributed = call(world, "persistence.sqlite.conversation._store.search:_attribute_ranked_corruption", Args::new([conn.clone(), table.get(), match_query.get(), order_by_sql.get(), exc.clone()])).await?;
if is_same(&attributed, &exc) {
return Err(error_4.clone());
}
return Err(raised_from(world, &attributed, &exc).await);
}).await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.search:_detach_fts_for_search`
fn detach_fts_for_search(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let exc = locals.take("exc");
        if !(world
            .is_true(&world.get(&holder, "read_only").await?)
            .await?)
        {
            return call(
                world,
                "persistence.sqlite.conversation._store.search:_enter_fts_fail_open",
                Args::new([holder.clone(), exc.clone()]),
            )
            .await;
        }
        if !(world.is_true(&world.get(&holder, "_fts_enabled").await?).await?) || !(world.is_true(&call(world, "persistence.sqlite.conversation._store.search:is_fts_scoped_corruption_error", Args::new([exc.clone()])).await?).await?) {
return Ok(Val::Bool(false));
}
        world.call(&world.look_up("persistence.sqlite.conversation._store.search:logger").await?, "warning", Args::new([text("FTS search on a read-only handle hit index damage (%s); this handle answers from canonical rows. A writable handle that hits it detaches the index for repair, or run `hermes sessions optimize-storage`."), exc.clone()])).await?;
        call(
            world,
            "persistence.sqlite.conversation._store.search:_mark_fts_detached",
            Args::new([holder.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.conversation._store.search:_match_rows`
fn match_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let table = locals.take("table");
        let match_query = locals.take("match_query");
        let order_by_sql = locals.take("order_by_sql");
        let fail_open = locals.take("fail_open");
        let operational_debug = locals.take("operational_debug");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.conversation._store.search:_fts_match_read",
                    Args::new([
                        holder.clone(),
                        table.clone(),
                        match_query.clone(),
                        order_by_sql.clone(),
                    ])
                    .all_named(&kwargs, world)
                    .await?,
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:OperationalError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    if world.is_true(&operational_debug).await? {
                        world
                            .call(
                                &world
                                    .look_up("persistence.sqlite.conversation._store.search:logger")
                                    .await?,
                                "debug",
                                Args::new([operational_debug.clone()])
                                    .with("exc_info", error_2.clone()),
                            )
                            .await?;
                    }
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &world.look_up("sqlite3:DatabaseError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
if fail_open.is_none() || !(world.is_true(&call(world, "persistence.sqlite.conversation._store.search:_detach_fts_for_search", Args::new([holder.clone(), exc.clone()])).await?).await?) {
return Err(error_2.clone());
}
world.call(&world.look_up("persistence.sqlite.conversation._store.search:logger").await?, "warning", Args::new([text("%s FTS search hit a corruption error (%s); detached FTS and falling back to canonical LIKE."), fail_open.clone(), exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.search:_like_rows`
fn like_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let where_ = locals.shared("where");
        let params = locals.shared("params");
        let order_by = locals.shared("order_by");
        let limit_sql = locals.shared("limit_sql");
        let read = world.closure(
            "persistence.sqlite.conversation._store.search:_like_rows.<locals>.read",
            &[],
            like_rows_read,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("limit_sql", &limit_sql),
                ("order_by", &order_by),
                ("params", &params),
                ("where", &where_),
            ],
        );
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&holder, "_read_retrying_ioerr", Args::new([read.clone()]))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
            }
            all_1
        }))
    })
}

/// `persistence.sqlite.conversation._store.search:_like_rows.<locals>.read`
fn like_rows_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let limit_sql = locals.shared("limit_sql");
        let order_by = locals.shared("order_by");
        let params = locals.shared("params");
        let where_ = locals.shared("where");
        let terms = if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.search:_displayed",
                    Args::new([where_.get()]),
                )
                .await?,
            )
            .await?
        {
            list({
                let mut all_1 = Vec::new();
                all_1.extend(world.items(&where_.get()).await?);
                all_1.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.search:search_representative_sql",
                        Args::new([conn.clone()]),
                    )
                    .await?,
                );
                all_1
            })
        } else {
            where_.get()
        };
        let sql = call(
            world,
            "persistence.sqlite.conversation._store.search:_search_select_sql",
            Args::new([
                world
                    .look_up("persistence.sqlite.conversation._store.search:_LIKE_SNIPPET_SQL")
                    .await?,
                text("messages m"),
                terms.clone(),
                order_by.get(),
                limit_sql.get(),
                conn.clone(),
            ]),
        )
        .await?;
        world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.clone(), params.get()]))
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.search:_compile_like_boolean_query`
fn compile_like_boolean_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let query = locals.take("query");
        let groups = list(vec![list(vec![])]);
        let mut negate_next = Val::Bool(false);
        let mut term = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("persistence.sqlite.conversation._store.search:_LIKE_TOKEN_RE")
                        .await?,
                    "findall",
                    Args::new([query.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let raw_token = thing_2;
            let operator = world.call(&raw_token, "upper", Args::default()).await?;
            if equal(world, &operator, &text("OR")).await? {
                if world
                    .is_true(&item(world, &groups, &Val::Int(-1)).await?)
                    .await?
                {
                    world
                        .call(&groups, "append", Args::new([list(vec![])]))
                        .await?;
                }
                negate_next = Val::Bool(false);
                continue;
            }
            if contains(
                world,
                &set(world, vec![text("AND"), text("NEAR")]).await?,
                &operator,
            )
            .await?
            {
                continue;
            }
            if equal(world, &operator, &text("NOT")).await? {
                negate_next = Val::Bool(true);
                continue;
            }
            term = world
                .call(
                    &world
                        .call(
                            &world
                                .call(&raw_token, "strip", Args::new([text("\"")]))
                                .await?,
                            "strip",
                            Args::new([text("*")]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&term).await? {
                world
                    .call(
                        &item(world, &groups, &Val::Int(-1)).await?,
                        "append",
                        Args::new([Val::tuple([term.clone(), negate_next.clone()])]),
                    )
                    .await?;
                negate_next = Val::Bool(false);
            }
        }
        let compiled_groups = list(vec![]);
        let params = list(vec![]);
        let mut snippet_term = Val::None;
        let mut negated = Val::None;
        let mut each_3 = Each::of(world, &groups).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let group = thing_4;
            if !world.is_true(&group).await?
                || !({
                    let mut found_5 = false;
                    let mut each_7 = Each::of(world, &group).await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let _unused = part_9;
                        let negated_2 = part_10;
                        if !world.is_true(&negated_2).await? {
                            found_5 = true;
                            break 'search_6;
                        }
                    }
                    found_5
                })
            {
                continue;
            }
            let clauses = list(vec![]);
            let mut each_11 = Each::of(world, &group).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                term = part_13;
                negated = part_14;
                world.call(&clauses, "append", Args::new([if world.is_true(&negated).await? { { let mut shown_15 = String::new();
shown_15.push_str("NOT ");
shown_15 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.search:_LIKE_COALESCED_COLUMN_SQL").await?, ' ', "").await?;
Val::from(shown_15) } } else { world.look_up("persistence.sqlite.conversation._store.search:_LIKE_COALESCED_COLUMN_SQL").await? }])).await?;
                world
                    .call(
                        &params,
                        "extend",
                        Args::new([call(
                            world,
                            "persistence.sqlite.conversation._store.search:_like_params",
                            Args::new([term.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                if snippet_term.is_none() && !world.is_true(&negated).await? {
                    snippet_term = term.clone();
                }
            }
            world
                .call(
                    &compiled_groups,
                    "append",
                    Args::new([{
                        let mut shown_16 = String::new();
                        shown_16.push_str("(");
                        shown_16 += &shown(
                            world,
                            &world
                                .call(&text(" AND "), "join", Args::new([clauses.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_16.push_str(")");
                        Val::from(shown_16)
                    }]),
                )
                .await?;
        }
        Ok(Val::tuple([
            world
                .call(&text(" OR "), "join", Args::new([compiled_groups.clone()]))
                .await?,
            params.clone(),
            snippet_term.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.search:_search_messages_like_fallback`
fn search_messages_like_fallback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let query = locals.take("query");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let sort = locals.take("sort");
        let filters = locals.take("filters");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.search:_compile_like_boolean_query",
                Args::new([query.clone()]),
            )
            .await?,
        )
        .await?;
        let predicate = part_1;
        let params = part_2;
        let snippet_term = part_3;
        if !world.is_true(&predicate).await? || snippet_term.is_none() {
            return Ok(list(vec![]));
        }
        let where_ = list(vec![{
            let mut shown_4 = String::new();
            shown_4.push_str("(");
            shown_4 += &shown(world, &predicate, ' ', "").await?;
            shown_4.push_str(")");
            Val::from(shown_4)
        }]);
        call(
            world,
            "persistence.sqlite.conversation._store.search:_search_filter_clauses",
            Args::new([where_.clone(), params.clone()])
                .all_named(&filters, world)
                .await?,
        )
        .await?;
        let order = if world
            .is_instance(&sort, &world.name("builtins:str")?)
            .await?
            && (equal(
                world,
                &world
                    .call(
                        &world.call(&sort, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("oldest"),
            )
            .await?)
        {
            text("ASC")
        } else {
            text("DESC")
        };
        call(
            world,
            "persistence.sqlite.conversation._store.search:_like_rows",
            Args::new([
                holder.clone(),
                where_.clone(),
                list({
                    let mut all_5 = Vec::new();
                    all_5.push(snippet_term.clone());
                    all_5.extend(world.items(&params).await?);
                    all_5.push(limit.clone());
                    all_5.push(offset.clone());
                    all_5
                }),
            ])
            .with("order_by", {
                let mut shown_6 = String::new();
                shown_6.push_str("ORDER BY m.timestamp ");
                shown_6 += &shown(world, &order, ' ', "").await?;
                shown_6.push_str(", m.id ");
                shown_6 += &shown(world, &order, ' ', "").await?;
                Val::from(shown_6)
            })
            .with("limit_sql", text("LIMIT ? OFFSET ?")),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.search:_refresh_fts_stale_state`
fn refresh_fts_stale_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        if world
            .is_true(&world.get(&holder, "_fts_stale").await?)
            .await?
            || !(world
                .is_true(&world.get(&holder, "_fts_enabled").await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mut stale = Val::None;
        let mut done_1 = block(async {
            stale = world
                .call(
                    &holder,
                    "_read_one",
                    Args::new([
                        text("SELECT 1 FROM state_meta WHERE key = ? LIMIT 1"),
                        Val::tuple([world
                            .look_up("persistence.sqlite.conversation._store.search:FTS_STALE_KEY")
                            .await?]),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("sqlite3:Error").await?).await? {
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
        if !stale.is_none() {
            call(
                world,
                "persistence.sqlite.conversation._store.search:_mark_fts_detached",
                Args::new([holder.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.search:_finalize_search_matches`
fn finalize_search_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut matches = locals.take("matches");
        let result_fields = locals.take("result_fields");
        let mut match_ = Val::None;
        if result_fields.is_none() || (contains(world, &result_fields, &text("context")).await?) {
            let mut sql = Val::None;
            let mut conn = Val::None;
            let mut rows = Val::None;
            let mut row = Val::None;
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([
                        Val::Int(0),
                        call(world, "builtins:len", Args::new([matches.clone()])).await?,
                        Val::Int(500),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let start = thing_2;
                let batch = item(
                    world,
                    &matches,
                    &slice(
                        world,
                        start.clone(),
                        op(world, Op::Add, &start, &Val::Int(500)).await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
                let mut contexts = {
                    let new_3 = NewDict::default();
                    let mut each_4 = Each::of(world, &batch).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let match_2 = thing_5;
                        new_3.put(item(world, &match_2, &text("id")).await?, list(vec![]));
                    }
                    new_3.done()
                };
                let mut done_6 = block(async {
sql = world.call(&world.look_up("persistence.sqlite.conversation._store.search:_CONTEXT_WINDOW_SQL").await?, "format", Args::default().with("ids", world.call(&text(","), "join", Args::new([list({ let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &contexts).await?;
while let Some(thing_9) = each_8.next(world).await? {
let _unused = thing_9;
all_7.push(text("?"));
}
all_7 })])).await?)).await?;
let scope_10 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_12 = enter(world, &scope_10).await?;
let done_11 = block(async {
conn = entered_12;
rows = world.call(&world.call(&conn, "execute", Args::new([sql.clone(), call(world, "builtins:list", Args::new([contexts.clone()])).await?])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_10, done_11).await?;
let mut each_13 = Each::of(world, &rows).await?;
while let Some(thing_14) = each_13.next(world).await? {
row = thing_14;
world.call(&item(world, &contexts, &item(world, &row, &text("match_id")).await?).await?, "append", Args::new([row.clone()])).await?;
}
Ok(Flow::Next)
}).await;
                if let Err(error_15) = &done_6 {
                    let error_15 = error_15.clone();
                    if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                        done_6 = block(async {
                            contexts = NewDict::default().done();
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                done_6?;
                let mut each_16 = Each::of(world, &batch).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    match_ = thing_17;
                    let mut done_18 = block(async {
put_item(world, &match_, &text("context"), list({ let mut all_19 = Vec::new();
let mut each_20 = Each::of(world, &world.call(&contexts, "get", Args::new([item(world, &match_, &text("id")).await?, list(vec![])])).await?).await?;
while let Some(thing_21) = each_20.next(world).await? {
let row_2 = thing_21;
all_19.push({ let new_22 = NewDict::default();
new_22.put(text("role"), item(world, &row_2, &text("role")).await?);
new_22.put(text("content"), item(world, &call(world, "persistence.sqlite.conversation._store.search:_flatten_text", Args::new([call(world, "persistence.sqlite.conversation._store.search:_decode_content", Args::new([item(world, &row_2, &text("content")).await?])).await?])).await?, &slice(world, Val::None, Val::Int(200), Val::None).await?).await?);
new_22.done() });
}
all_19 })).await?;
Ok(Flow::Next)
}).await;
                    if let Err(error_23) = &done_18 {
                        let error_23 = error_23.clone();
                        if takes(world, &error_23, &world.name("builtins:Exception")?).await? {
                            done_18 = block(async {
                                put_item(world, &match_, &text("context"), list(vec![])).await?;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    done_18?;
                }
            }
        }
        let mut each_24 = Each::of(world, &matches).await?;
        while let Some(thing_25) = each_24.next(world).await? {
            match_ = thing_25;
            world
                .call(&match_, "pop", Args::new([text("content"), Val::None]))
                .await?;
        }
        if !result_fields.is_none() {
            matches = list({
                let mut all_26 = Vec::new();
                let mut each_27 = Each::of(world, &matches).await?;
                while let Some(thing_28) = each_27.next(world).await? {
                    let match_2 = thing_28;
                    all_26.push({
                        let new_29 = NewDict::default();
                        let mut each_30 = Each::of(world, &result_fields).await?;
                        while let Some(thing_31) = each_30.next(world).await? {
                            let field = thing_31;
                            if !(contains(world, &match_2, &field).await?) {
                                continue;
                            }
                            new_29.put(field.clone(), item(world, &match_2, &field).await?);
                        }
                        new_29.done()
                    });
                }
                all_26
            });
        }
        Ok(matches.clone())
    })
}

/// `persistence.sqlite.conversation._store.search:_search_admission`
fn search_admission(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        if !(world
            .is_true(&world.get(&holder, "_wal_active").await?)
            .await?)
            || world
                .is_true(&world.get(&holder, "read_only").await?)
                .await?
            || (!call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&holder, "_thread_read_conn").await?,
                    text("conn"),
                    Val::None,
                ]),
            )
            .await?
            .is_none())
        {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let scope_1 = world.get(&holder, "_read_budget.search_permits").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.search:search_messages`
fn search_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let query = locals.take("query");
        let source_filter = locals.take("source_filter");
        let exclude_sources = locals.take("exclude_sources");
        let role_filter = locals.take("role_filter");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let sort = locals.take("sort");
        let include_inactive = locals.take("include_inactive");
        let fields = locals.take("fields");
        let after_ts = locals.take("after_ts");
        let before_ts = locals.take("before_ts");
        let session_ids = locals.take("session_ids");
        let compacted_in_session = locals.take("compacted_in_session");
        let started = call(world, "time:time", Args::default()).await?;
        let mut searching_from = Val::None;
        let mut rows = Val::None;
        let done_1 = block(async {
            let scope_2 = call(
                world,
                "persistence.sqlite.conversation._store.search:_search_admission",
                Args::new([holder.clone()]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                searching_from = call(world, "time:time", Args::default()).await?;
                rows = call(
                    world,
                    "persistence.sqlite.conversation._store.search:_search_messages_impl",
                    Args::new([holder.clone(), query.clone()])
                        .with("source_filter", source_filter.clone())
                        .with("exclude_sources", exclude_sources.clone())
                        .with("role_filter", role_filter.clone())
                        .with("limit", limit.clone())
                        .with("offset", offset.clone())
                        .with("sort", sort.clone())
                        .with("include_inactive", include_inactive.clone())
                        .with("fields", fields.clone())
                        .with("after_ts", after_ts.clone())
                        .with("before_ts", before_ts.clone())
                        .with("session_ids", session_ids.clone())
                        .with("compacted_in_session", compacted_in_session.clone()),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            return Ok(Flow::Return(rows.clone()));
        })
        .await;
        block(async {
let ended = call(world, "time:time", Args::default()).await?;
let elapsed_ms = op(world, Op::Mul, &op(world, Op::Sub, &ended, &{ let first_5 = searching_from.clone();
if world.is_true(&first_5).await? { first_5 } else { ended.clone() } }).await?, &Val::Float(1000.0)).await?;
let waited_ms = op(world, Op::Mul, &op(world, Op::Sub, &{ let first_6 = searching_from.clone();
if world.is_true(&first_6).await? { first_6 } else { ended.clone() } }, &started).await?, &Val::Float(1000.0)).await?;
if ordered(world, &elapsed_ms, &call(world, "persistence.sqlite.conversation._store.search:_search_slow_ms", Args::default()).await?, std::cmp::Ordering::is_ge).await? {
world.call(&world.look_up("persistence.sqlite.conversation._store.search:logger").await?, "info", Args::new([text("slow session search: path=%s elapsed=%.0fms admission_wait=%.0fms rows=%s query=%r"), call(world, "persistence.sqlite.conversation._store.search:_describe_search_path", Args::new([holder.clone(), query.clone()])).await?, elapsed_ms.clone(), waited_ms.clone(), if !rows.is_none() { call(world, "builtins:len", Args::new([rows.clone()])).await? } else { text("err") }, item(world, &query, &slice(world, Val::None, Val::Int(200), Val::None).await?).await?])).await?;
}
Ok(Flow::Next)
}).await?;
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.search:_search_messages_stale`
fn search_messages_stale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let query = locals.take("query");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let sort = locals.take("sort");
        let filters = locals.take("filters");
        let result_fields = locals.take("result_fields");
        let mut matches = call(
            world,
            "persistence.sqlite.conversation._store.search:_search_messages_like_fallback",
            Args::new([holder.clone(), query.clone()])
                .with("limit", limit.clone())
                .with("offset", offset.clone())
                .with("sort", sort.clone())
                .all_named(&filters, world)
                .await?,
        )
        .await?;
        let relaxed = if world.is_true(&matches).await?
            || world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.search:_contains_cjk",
                        Args::new([query.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            Val::None
        } else {
            call(
                world,
                "persistence.sqlite.conversation._store.search:_or_relaxed_query",
                Args::new([query.clone()]),
            )
            .await?
        };
        if !relaxed.is_none() {
            matches = call(
                world,
                "persistence.sqlite.conversation._store.search:_search_messages_like_fallback",
                Args::new([holder.clone(), relaxed.clone()])
                    .with("limit", limit.clone())
                    .with("offset", offset.clone())
                    .with("sort", sort.clone())
                    .all_named(&filters, world)
                    .await?,
            )
            .await?;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.search:_finalize_search_matches",
            Args::new([holder.clone(), matches.clone()])
                .with("result_fields", result_fields.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.search:_search_messages_impl`
fn search_messages_impl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let mut query = locals.take("query");
        let source_filter = locals.take("source_filter");
        let exclude_sources = locals.take("exclude_sources");
        let role_filter = locals.take("role_filter");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let sort = locals.take("sort");
        let include_inactive = locals.take("include_inactive");
        let fields = locals.take("fields");
        let after_ts = locals.take("after_ts");
        let before_ts = locals.take("before_ts");
        let session_ids = locals.take("session_ids");
        let compacted_in_session = locals.take("compacted_in_session");
        let result_fields = call(
            world,
            "persistence.sqlite.conversation._store.search:_search_message_fields",
            Args::new([fields.clone()]),
        )
        .await?;
        if !world.is_true(&query).await?
            || !(world
                .is_true(&world.call(&query, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(list(vec![]));
        }
        query = call(
            world,
            "persistence.sqlite.conversation._store.search:_sanitize_fts5_query",
            Args::new([query.clone()]),
        )
        .await?;
        if !world.is_true(&query).await? {
            return Ok(list(vec![]));
        }
        let filters = {
            let new_1 = NewDict::default();
            new_1.put(text("include_inactive"), include_inactive.clone());
            new_1.put(text("source_filter"), source_filter.clone());
            new_1.put(text("exclude_sources"), exclude_sources.clone());
            new_1.put(text("role_filter"), role_filter.clone());
            new_1.put(text("after_ts"), after_ts.clone());
            new_1.put(text("before_ts"), before_ts.clone());
            new_1.put(text("session_ids"), session_ids.clone());
            new_1.put(text("compacted_in_session"), compacted_in_session.clone());
            new_1.done()
        };
        let mut matches = Val::None;
        if world.is_true(&role_filter).await?
            && (contains(world, &role_filter, &text("tool")).await?)
        {
            matches = call(
                world,
                "persistence.sqlite.conversation._store.search:_search_messages_like_fallback",
                Args::new([holder.clone(), query.clone()])
                    .with("limit", limit.clone())
                    .with("offset", offset.clone())
                    .with("sort", sort.clone())
                    .all_named(&filters, world)
                    .await?,
            )
            .await?;
            return call(
                world,
                "persistence.sqlite.conversation._store.search:_finalize_search_matches",
                Args::new([holder.clone(), matches.clone()])
                    .with("result_fields", result_fields.clone()),
            )
            .await;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.search:_refresh_fts_stale_state",
            Args::new([holder.clone()]),
        )
        .await?;
        if world
            .is_true(&world.get(&holder, "_fts_stale").await?)
            .await?
        {
            return call(
                world,
                "persistence.sqlite.conversation._store.search:_search_messages_stale",
                Args::new([
                    holder.clone(),
                    query.clone(),
                    limit.clone(),
                    offset.clone(),
                    sort.clone(),
                    filters.clone(),
                    result_fields.clone(),
                ]),
            )
            .await;
        }
        if !(world
            .is_true(&world.get(&holder, "_fts_enabled").await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let order_by_sql = world
            .call(
                &world
                    .look_up("persistence.sqlite.conversation._store.search:_FTS_ORDER_BY")
                    .await?,
                "get",
                Args::new([
                    if world
                        .is_instance(&sort, &world.name("builtins:str")?)
                        .await?
                    {
                        world
                            .call(
                                &world.call(&sort, "strip", Args::default()).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?
                    } else {
                        Val::None
                    },
                    world
                        .look_up("persistence.sqlite.conversation._store.search:_FTS_RANK_ORDER_BY")
                        .await?,
                ]),
            )
            .await?;
        let route = {
            let new_2 = NewDict::default();
            new_2.put(text("order_by_sql"), order_by_sql.clone());
            new_2.put(text("limit"), limit.clone());
            new_2.put(text("offset"), offset.clone());
            new_2.put(text("include_inactive"), include_inactive.clone());
            new_2.put(text("source_filter"), source_filter.clone());
            new_2.put(text("exclude_sources"), exclude_sources.clone());
            new_2.put(text("role_filter"), role_filter.clone());
            new_2.put(text("after_ts"), after_ts.clone());
            new_2.put(text("before_ts"), before_ts.clone());
            new_2.put(text("session_ids"), session_ids.clone());
            new_2.put(text("compacted_in_session"), compacted_in_session.clone());
            new_2.done()
        };
        let wants_unindexed_rows = {
            let first_8 = {
                let first_9 =
                    call(world, "builtins:bool", Args::new([role_filter.clone()])).await?;
                if world.is_true(&first_9).await? {
                    Val::Bool(contains(world, &role_filter, &text("tool")).await?)
                } else {
                    first_9
                }
            };
            if world.is_true(&first_8).await? {
                first_8
            } else {
                {
                    let first_7 =
                        call(world, "builtins:bool", Args::new([source_filter.clone()])).await?;
                    if world.is_true(&first_7).await? {
                        Val::Bool({
                            let mut found_3 = false;
                            let mut each_5 = Each::of(world, &source_filter).await?;
                            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                                let src = thing_6;
                                if contains(world, &world.look_up("persistence.sqlite.conversation._store.search:FTS_TRIGRAM_EXCLUDED_SOURCES").await?, &src).await? {
found_3 = true;
break 'search_4;
}
                            }
                            found_3
                        })
                    } else {
                        first_7
                    }
                }
            }
        };
        let is_cjk = call(
            world,
            "persistence.sqlite.conversation._store.search:_contains_cjk",
            Args::new([query.clone()]),
        )
        .await?;
        let mut exc = Val::None;
        if world.is_true(&is_cjk).await? {
            matches = call(
                world,
                "persistence.sqlite.conversation._store.search:_search_cjk",
                Args::new([
                    holder.clone(),
                    query.clone(),
                    wants_unindexed_rows.clone(),
                    route.clone(),
                ]),
            )
            .await?;
        } else {
            let mut done_10 = block(async {
                matches = call(
                    world,
                    "persistence.sqlite.conversation._store.search:_fts_match_read",
                    Args::new([holder.clone(), text("messages_fts"), query.clone()])
                        .all_named(&route, world)
                        .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(
                    world,
                    &error_11,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    done_10 = block(async {
                        return Ok(Flow::Return(list(vec![])));
                    })
                    .await;
                } else if takes(
                    world,
                    &error_11,
                    &world.look_up("sqlite3:DatabaseError").await?,
                )
                .await?
                {
                    exc = Val::from(error_11.clone());
                    done_10 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.search:_detach_fts_for_search", Args::new([holder.clone(), exc.clone()])).await?).await?) {
return Err(error_11.clone());
}
return Ok(Flow::Return(call(world, "persistence.sqlite.conversation._store.search:_search_messages_stale", Args::new([holder.clone(), query.clone(), limit.clone(), offset.clone(), sort.clone(), filters.clone(), result_fields.clone()])).await?));
}).await;
                }
            }
            match done_10? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        if (!call(
            world,
            "persistence.sqlite.conversation._store.search:fts_rebuild_status",
            Args::new([holder.clone()]),
        )
        .await?
        .is_none())
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                &limit,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            let mut done_12 = block(async {
                let gap_matches = call(
                    world,
                    "persistence.sqlite.conversation._store.search:_search_unindexed_gap",
                    Args::new([
                        holder.clone(),
                        query.clone(),
                        op(
                            world,
                            Op::Sub,
                            &limit,
                            &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                        )
                        .await?,
                    ])
                    .all_named(&filters, world)
                    .await?,
                )
                .await?;
                let seen_ids = set(world, {
                    let mut all_13 = Vec::new();
                    let mut each_14 = Each::of(world, &matches).await?;
                    while let Some(thing_15) = each_14.next(world).await? {
                        let m = thing_15;
                        all_13.push(item(world, &m, &text("id")).await?);
                    }
                    all_13
                })
                .await?;
                world
                    .call(
                        &matches,
                        "extend",
                        Args::new([list({
                            let mut all_16 = Vec::new();
                            let mut each_17 = Each::of(world, &gap_matches).await?;
                            while let Some(thing_18) = each_17.next(world).await? {
                                let m = thing_18;
                                if !(!contains(
                                    world,
                                    &seen_ids,
                                    &item(world, &m, &text("id")).await?,
                                )
                                .await?)
                                {
                                    continue;
                                }
                                all_16.push(m.clone());
                            }
                            all_16
                        })]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_19) = &done_12 {
                let error_19 = error_19.clone();
                if takes(
                    world,
                    &error_19,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    exc = Val::from(error_19.clone());
                    done_12 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("persistence.sqlite.conversation._store.search:logger")
                                    .await?,
                                "debug",
                                Args::new([
                                    text("Unindexed-gap supplement skipped: %s"),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_12?;
        }
        if !world.is_true(&matches).await?
            && !world.is_true(&is_cjk).await?
            && !(world
                .is_true(&call(world, "builtins:bool", Args::new([role_filter.clone()])).await?)
                .await?
                && (contains(world, &role_filter, &text("tool")).await?))
        {
            let fb_query = call(
                world,
                "persistence.sqlite.conversation._store.search:_quote_fts_tokens",
                Args::new([world
                    .call(
                        &world.call(&query, "strip", Args::new([text("\"")])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&world.get(&holder, "_trigram_available").await?).await? && world.is_true(&call(world, "persistence.sqlite.conversation._store.search:_trigram_eligible_tokens", Args::new([query.clone()])).await?).await? {
matches = { let first_20 = call(world, "persistence.sqlite.conversation._store.search:_match_rows", Args::new([holder.clone(), text("messages_fts_trigram"), fb_query.clone()]).with("fail_open", text("Trigram")).all_named(&route, world).await?).await?;
if world.is_true(&first_20).await? { first_20 } else { matches.clone() } };
}
        }
        if !world.is_true(&matches).await?
            && !world.is_true(&is_cjk).await?
            && !(world
                .is_true(&world.get(&holder, "_fts_stale").await?)
                .await?)
        {
            let relaxed = call(
                world,
                "persistence.sqlite.conversation._store.search:_or_relaxed_query",
                Args::new([query.clone()]),
            )
            .await?;
            if !relaxed.is_none() {
                matches = {
                    let first_21 = call(
                        world,
                        "persistence.sqlite.conversation._store.search:_match_rows",
                        Args::new([holder.clone(), text("messages_fts"), relaxed.clone()])
                            .with("fail_open", text("OR-relaxed"))
                            .with(
                                "operational_debug",
                                text("OR-relaxed FTS retry failed; keeping empty result"),
                            )
                            .all_named(&route, world)
                            .await?,
                    )
                    .await?;
                    if world.is_true(&first_21).await? {
                        first_21
                    } else {
                        matches.clone()
                    }
                };
            }
        }
        if !world.is_true(&matches).await?
            && world
                .is_true(&world.get(&holder, "_fts_stale").await?)
                .await?
        {
            return call(
                world,
                "persistence.sqlite.conversation._store.search:_search_messages_stale",
                Args::new([
                    holder.clone(),
                    query.clone(),
                    limit.clone(),
                    offset.clone(),
                    sort.clone(),
                    filters.clone(),
                    result_fields.clone(),
                ]),
            )
            .await;
        }
        call(
            world,
            "persistence.sqlite.conversation._store.search:_finalize_search_matches",
            Args::new([holder.clone(), matches.clone()])
                .with("result_fields", result_fields.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.search:_search_cjk`
fn search_cjk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let query = locals.take("query");
        let wants_unindexed_rows = locals.take("wants_unindexed_rows");
        let route = locals.take("route");
        let raw_query = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "persistence.sqlite.conversation._store.search:_strip_cjk_wildcards",
                            Args::new([query.clone()]),
                        )
                        .await?,
                        "strip",
                        Args::new([text("\"")]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let match_query = call(
            world,
            "persistence.sqlite.conversation._store.search:_quote_fts_tokens",
            Args::new([raw_query.clone()]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.conversation._store.search:_trigram_route_ok",
                    Args::new([holder.clone(), raw_query.clone()]),
                )
                .await?,
            )
            .await?
            && !world.is_true(&wants_unindexed_rows).await?
        {
            let matches = call(
                world,
                "persistence.sqlite.conversation._store.search:_match_rows",
                Args::new([
                    holder.clone(),
                    text("messages_fts_trigram"),
                    match_query.clone(),
                ])
                .with("fail_open", text("Trigram"))
                .all_named(&route, world)
                .await?,
            )
            .await?;
            if !matches.is_none() {
                return Ok(matches.clone());
            }
        }
        let non_op_tokens = {
            let first_1 = call(
                world,
                "persistence.sqlite.conversation._store.search:_non_operator_tokens",
                Args::new([raw_query.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![raw_query.clone()])
            }
        };
        let like_params = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &non_op_tokens).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let tok = thing_4;
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.search:_like_params",
                        Args::new([tok.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let p = thing_6;
                    all_2.push(p.clone());
                }
            }
            all_2
        });
        let like_where = list(vec![{
            let mut shown_7 = String::new();
            shown_7.push_str("(");
            shown_7 += &shown(world, &world.call(&text(" OR "), "join", Args::new([op(world, Op::Mul, &list(vec![world.look_up("persistence.sqlite.conversation._store.search:_LIKE_ANY_COLUMN_SQL").await?]), &call(world, "builtins:len", Args::new([non_op_tokens.clone()])).await?).await?])).await?, ' ', "").await?;
            shown_7.push_str(")");
            Val::from(shown_7)
        }]);
        call(
            world,
            "persistence.sqlite.conversation._store.search:_search_filter_clauses",
            Args::new([like_where.clone(), like_params.clone()])
                .with(
                    "include_inactive",
                    item(world, &route, &text("include_inactive")).await?,
                )
                .with(
                    "source_filter",
                    item(world, &route, &text("source_filter")).await?,
                )
                .with(
                    "exclude_sources",
                    item(world, &route, &text("exclude_sources")).await?,
                )
                .with(
                    "role_filter",
                    item(world, &route, &text("role_filter")).await?,
                )
                .with("after_ts", item(world, &route, &text("after_ts")).await?)
                .with("before_ts", item(world, &route, &text("before_ts")).await?)
                .with(
                    "session_ids",
                    item(world, &route, &text("session_ids")).await?,
                )
                .with(
                    "compacted_in_session",
                    item(world, &route, &text("compacted_in_session")).await?,
                ),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.search:_like_rows",
            Args::new([
                holder.clone(),
                like_where.clone(),
                list({
                    let mut all_8 = Vec::new();
                    all_8.push(item(world, &non_op_tokens, &Val::Int(0)).await?);
                    all_8.extend(world.items(&like_params).await?);
                    all_8.push(item(world, &route, &text("limit")).await?);
                    all_8.push(item(world, &route, &text("offset")).await?);
                    all_8
                }),
            ])
            .with("order_by", text("ORDER BY m.timestamp DESC"))
            .with("limit_sql", text("LIMIT ? OFFSET ?")),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.search:_search_unindexed_gap`
fn search_unindexed_gap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let fts_query = locals.take("fts_query");
        let limit = locals.take("limit");
        let filters = locals.take("filters");
        let status = call(
            world,
            "persistence.sqlite.conversation._store.search:fts_rebuild_status",
            Args::new([holder.clone()]),
        )
        .await?;
        if status.is_none()
            || (ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(list(vec![]));
        }
        let terms = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.iterator(&list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&world.look_up("persistence.sqlite.conversation._store.search:_LIKE_TOKEN_RE").await?, "findall", Args::new([fts_query.clone()])).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let t = thing_6;
all_4.push(world.call(&world.call(&world.call(&t, "strip", Args::new([text("\"")])).await?, "strip", Args::new([text("*")])).await?, "strip", Args::default()).await?);
}
all_4 })).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let tok = thing_3;
                if !(world.is_true(&tok).await?
                    && (!contains(
                        world,
                        &world
                            .look_up(
                                "persistence.sqlite.conversation._store.search:_LIKE_SKIP_TOKENS",
                            )
                            .await?,
                        &world.call(&tok, "upper", Args::default()).await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(tok.clone());
            }
            all_1
        });
        if !world.is_true(&terms).await? {
            return Ok(list(vec![]));
        }
        let where_ = list({
            let mut all_7 = Vec::new();
            all_7.push(text("m.id > ? AND m.id <= ?"));
            all_7.extend(world.items(&op(world, Op::Mul, &list(vec![world.look_up("persistence.sqlite.conversation._store.search:_LIKE_ANY_COLUMN_SQL").await?]), &call(world, "builtins:len", Args::new([terms.clone()])).await?).await?).await?);
            all_7
        });
        let params = list({
            let mut all_8 = Vec::new();
            all_8.push(item(world, &status, &text("indexed")).await?);
            all_8.push(item(world, &status, &text("total")).await?);
            all_8.extend(world.items(&world.iterator(&list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &terms).await?;
while let Some(thing_11) = each_10.next(world).await? {
let term = thing_11;
let mut each_12 = Each::of(world, &call(world, "persistence.sqlite.conversation._store.search:_like_params", Args::new([term.clone()])).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let p = thing_13;
all_9.push(p.clone());
}
}
all_9 })).await?).await?);
            all_8
        });
        call(
            world,
            "persistence.sqlite.conversation._store.search:_search_filter_clauses",
            Args::new([where_.clone(), params.clone()])
                .all_named(&filters, world)
                .await?,
        )
        .await?;
        call(
            world,
            "persistence.sqlite.conversation._store.search:_like_rows",
            Args::new([
                holder.clone(),
                where_.clone(),
                list({
                    let mut all_14 = Vec::new();
                    all_14.push(item(world, &terms, &Val::Int(0)).await?);
                    all_14.extend(world.items(&params).await?);
                    all_14.push(limit.clone());
                    all_14
                }),
            ])
            .with("order_by", text("ORDER BY m.timestamp DESC"))
            .with("limit_sql", text("LIMIT ?")),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.search:search_sessions_by_id`
fn search_sessions_by_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let query = locals.take("query");
        let limit = locals.take("limit");
        let include_archived = locals.take("include_archived");
        let source = locals.take("source");
        let sources = locals.take("sources");
        let exclude_sources = locals.take("exclude_sources");
        let needle = Shared::of(
            world
                .call(
                    &world
                        .call(
                            &{
                                let first_1 = query.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        );
        if !world.is_true(&needle.get()).await?
            || (ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(list(vec![]));
        }
        let candidates = call(
            world,
            "persistence.sqlite.conversation._store.search:list_sessions_rich",
            Args::new([holder.clone()])
                .with("source", source.clone())
                .with("sources", sources.clone())
                .with("exclude_sources", exclude_sources.clone())
                .with(
                    "limit",
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            op(world, Op::Mul, &limit, &Val::Int(4)).await?,
                            limit.clone(),
                        ]),
                    )
                    .await?,
                )
                .with("offset", Val::Int(0))
                .with("include_archived", include_archived.clone())
                .with("order_by_last_active", Val::Bool(true))
                .with("id_query", needle.get()),
        )
        .await?;
        let score = Shared::of(world.closure(
            "persistence.sqlite.conversation._store.search:search_sessions_by_id.<locals>.score",
            &[],
            search_sessions_by_id_score,
            vec![Param {
                name: "row",
                kind: "",
                default: None,
            }],
            &[("needle", &needle)],
        ));
        let ranked = call(world, "builtins:sorted", Args::new([call(world, "builtins:enumerate", Args::new([candidates.clone()])).await?]).with("key", world.closure("persistence.sqlite.conversation._store.search:search_sessions_by_id.<locals>.<lambda>", &[], search_sessions_by_id_lambda, vec![Param { name: "item", kind: "", default: None }], &[("score", &score)]))).await?;
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &item(
                    world,
                    &ranked,
                    &slice(world, Val::None, limit.clone(), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let _unused = part_5;
                let row = part_6;
                all_2.push(row.clone());
            }
            all_2
        }))
    })
}

/// `persistence.sqlite.conversation._store.search:search_sessions_by_id.<locals>.score`
fn search_sessions_by_id_score(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let needle = locals.shared("needle");
        let normalized = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 = world.call(&row, "get", Args::new([text("id")])).await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_5 = world
                                .call(&row, "get", Args::new([text("_lineage_root_id")]))
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let v = thing_3;
                if !world.is_true(&v).await? {
                    continue;
                }
                all_1.push(world.call(&v, "lower", Args::default()).await?);
            }
            all_1
        });
        if {
            let mut found_6 = false;
            let mut each_8 = Each::of(world, &normalized).await?;
            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                let value = thing_9;
                if equal(world, &value, &needle.get()).await? {
                    found_6 = true;
                    break 'search_7;
                }
            }
            found_6
        } {
            return Ok(Val::Int(0));
        }
        Ok(
            if {
                let mut found_10 = false;
                let mut each_12 = Each::of(world, &normalized).await?;
                'search_11: while let Some(thing_13) = each_12.next(world).await? {
                    let value = thing_13;
                    if world
                        .is_true(
                            &world
                                .call(&value, "startswith", Args::new([needle.get()]))
                                .await?,
                        )
                        .await?
                    {
                        found_10 = true;
                        break 'search_11;
                    }
                }
                found_10
            } {
                Val::Int(1)
            } else {
                Val::Int(2)
            },
        )
    })
}

/// `persistence.sqlite.conversation._store.search:search_sessions_by_id.<locals>.<lambda>`
fn search_sessions_by_id_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        let score = locals.shared("score");
        Ok(Val::tuple([
            world
                .call(
                    &score.get(),
                    "__call__",
                    Args::new([item(world, &item_, &Val::Int(1)).await?]),
                )
                .await?,
            item(world, &item_, &Val::Int(0)).await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.search:rebuild_fts`
fn rebuild_fts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        world
            .call(&holder, "_raise_if_db_corrupt", Args::default())
            .await?;
        let mut rebuilt = Val::Int(0);
        let scope_1 = call(
            world,
            "persistence.sqlite.conversation._store.search:fts_rebuild_admission",
            Args::new([world.get(&holder, "db_path").await?]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let admitted = entered_3;
if !world.is_true(&admitted).await? {
world.call(&world.look_up("persistence.sqlite.conversation._store.search:logger").await?, "warning", Args::new([text("Deferred in-place FTS rebuild: another process holds the rebuild authority for this state.db.")])).await?;
return Ok(Flow::Return(Val::Int(0)));
}
let scope_4 = world.get(&holder, "_lock").await?;
enter(world, &scope_4).await?;
let done_5 = block(async {
world.call(&holder, "_raise_if_db_replaced", Args::default()).await?;
let conn = if !world.get(&holder, "_conn").await?.is_none() { world.get(&holder, "_conn").await? } else { world.call(&holder, "_reopen_after_close_locked", Args::default().with("context", text("write"))).await? };
let mut exc = Val::None;
let mut each_6 = Each::of(world, &call(world, "persistence.sqlite.conversation._store.search:_present_fts_tables", Args::new([holder.clone()])).await?).await?;
while let Some(thing_7) = each_6.next(world).await? {
let tbl = thing_7;
let mut done_8 = block(async {
world.call(&conn, "execute", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("INSERT INTO ");
shown_9 += &shown(world, &tbl, ' ', "").await?;
shown_9.push_str("(");
shown_9 += &shown(world, &tbl, ' ', "").await?;
shown_9.push_str(") VALUES('rebuild')");
Val::from(shown_9) }])).await?;
world.call(&conn, "commit", Args::default()).await?;
rebuilt = change(world, Op::Add, &rebuilt, &Val::Int(1)).await?;
Ok(Flow::Next)
}).await;
if let Err(error_10) = &done_8 {
let error_10 = error_10.clone();
if takes(world, &error_10, &world.look_up("sqlite3:DatabaseError").await?).await? {
exc = Val::from(error_10.clone());
done_8 = block(async {
world.call(&conn, "rollback", Args::default()).await?;
if world.is_true(&call(world, "persistence.sqlite.conversation._store.search:is_malformed_db_error", Args::new([exc.clone()])).await?).await? {
world.call(&world.look_up("persistence.sqlite.conversation._store.search:logger").await?, "error", Args::new([text("FTS rebuild failed with a corruption-class error for %s: %s; run 'hermes sessions repair' (or 'hermes doctor --fix') to rebuild the index offline"), tbl.clone(), exc.clone()])).await?;
}
else {
world.call(&world.look_up("persistence.sqlite.conversation._store.search:logger").await?, "warning", Args::new([text("FTS rebuild failed for %s: %s"), tbl.clone(), exc.clone()])).await?;
}
Ok(Flow::Next)
}).await;
}
}
done_8?;
}
Ok(Flow::Next)
}).await;
leave(world, &scope_4, done_5).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(rebuilt.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.search:_BackfillProgress.info",
        backfill_progress_info
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_slow_ms",
        search_slow_ms
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_is_cjk",
        is_cjk
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_non_operator_tokens",
        non_operator_tokens
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_quote_fts_tokens",
        quote_fts_tokens
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_like_params",
        like_params
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_strip_cjk_wildcards",
        strip_cjk_wildcards
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_flatten_text",
        flatten_text
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_select_sql",
        search_select_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_displayed",
        displayed
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_filter_clauses",
        search_filter_clauses
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_message_fields",
        search_message_fields
    ),
    code!(
        "persistence.sqlite.conversation._store.search:fts_rebuild_status",
        fts_rebuild_status
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_backfill_progress",
        backfill_progress
    ),
    code!(
        "persistence.sqlite.conversation._store.search:get_anchored_view",
        get_anchored_view
    ),
    code!(
        "persistence.sqlite.conversation._store.search:get_anchored_view.<locals>._bookend",
        get_anchored_view_bookend
    ),
    code!(
        "persistence.sqlite.conversation._store.search:get_anchored_view.<locals>._hydrate",
        get_anchored_view_hydrate
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_sanitize_fts5_query",
        sanitize_fts5_query
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_sanitize_fts5_query.<locals>._hold",
        sanitize_fts5_query_hold
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_contains_cjk",
        contains_cjk
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_count_cjk",
        count_cjk
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_or_relaxed_query",
        or_relaxed_query
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_trigram_eligible_tokens",
        trigram_eligible_tokens
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_has_short_cjk_token",
        has_short_cjk_token
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_trigram_route_ok",
        trigram_route_ok
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_describe_search_path",
        describe_search_path
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_fts_match_sql",
        fts_match_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_RankProbeIoerr.__init__",
        rank_probe_ioerr_init
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_attribute_ranked_corruption",
        attribute_ranked_corruption
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_fts_match_read",
        fts_match_read
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_fts_match_read.<locals>.read",
        fts_match_read_read
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_detach_fts_for_search",
        detach_fts_for_search
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_match_rows",
        match_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_like_rows",
        like_rows
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_like_rows.<locals>.read",
        like_rows_read
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_compile_like_boolean_query",
        compile_like_boolean_query
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_messages_like_fallback",
        search_messages_like_fallback
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_refresh_fts_stale_state",
        refresh_fts_stale_state
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_finalize_search_matches",
        finalize_search_matches
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_admission",
        search_admission
    ),
    code!(
        "persistence.sqlite.conversation._store.search:search_messages",
        search_messages
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_messages_stale",
        search_messages_stale
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_messages_impl",
        search_messages_impl
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_cjk",
        search_cjk
    ),
    code!(
        "persistence.sqlite.conversation._store.search:_search_unindexed_gap",
        search_unindexed_gap
    ),
    code!(
        "persistence.sqlite.conversation._store.search:search_sessions_by_id",
        search_sessions_by_id
    ),
    code!(
        "persistence.sqlite.conversation._store.search:search_sessions_by_id.<locals>.score",
        search_sessions_by_id_score
    ),
    code!(
        "persistence.sqlite.conversation._store.search:search_sessions_by_id.<locals>.<lambda>",
        search_sessions_by_id_lambda
    ),
    code!(
        "persistence.sqlite.conversation._store.search:rebuild_fts",
        rebuild_fts
    ),
];
