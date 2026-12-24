//! `persistence.sqlite.conversation._store.tool_preview` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.tool_preview:_sql_in_list`
fn sql_in_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = locals.take("names");
        let named_prefix = locals.take("named_prefix");
        if !named_prefix.is_none() {
            let params = NewDict::default().done();
            let placeholders = list(vec![]);
            let mut each_1 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([names.clone()])).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let idx = part_3;
                let name = part_4;
                let key = {
                    let mut shown_5 = String::new();
                    shown_5 += &shown(world, &named_prefix, ' ', "").await?;
                    shown_5.push_str("_");
                    shown_5 += &shown(world, &idx, ' ', "").await?;
                    Val::from(shown_5)
                };
                put_item(world, &params, &key, name.clone()).await?;
                world
                    .call(
                        &placeholders,
                        "append",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str(":");
                            shown_6 += &shown(world, &key, ' ', "").await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?;
            }
            return Ok(Val::tuple([
                world
                    .call(&text(", "), "join", Args::new([placeholders.clone()]))
                    .await?,
                params.clone(),
            ]));
        }
        Ok(Val::tuple([
            world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &names).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let _unused = thing_9;
                            all_7.push(text("?"));
                        }
                        all_7
                    })]),
                )
                .await?,
            call(world, "builtins:list", Args::new([names.clone()])).await?,
        ]))
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:_table_columns`
fn table_columns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([text("PRAGMA table_info(messages)")]),
                                )
                                .await?,
                            "fetchall",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &Val::Int(1)).await?]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:_json_scalar_expr`
fn json_scalar_expr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let col = locals.take("col");
        let key = locals.take("key");
        let max_str_expr = locals.take("max_str_expr");
        let path = {
            let mut shown_1 = String::new();
            shown_1.push_str("'$.");
            shown_1 += &shown(world, &key, ' ', "").await?;
            shown_1.push_str("'");
            Val::from(shown_1)
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("CASE json_type(");
            shown_2 += &shown(world, &col, ' ', "").await?;
            shown_2.push_str(", ");
            shown_2 += &shown(world, &path, ' ', "").await?;
            shown_2.push_str(") WHEN 'true' THEN json('true') WHEN 'false' THEN json('false') WHEN 'integer' THEN json_extract(");
            shown_2 += &shown(world, &col, ' ', "").await?;
            shown_2.push_str(", ");
            shown_2 += &shown(world, &path, ' ', "").await?;
            shown_2.push_str(") WHEN 'real' THEN json_extract(");
            shown_2 += &shown(world, &col, ' ', "").await?;
            shown_2.push_str(", ");
            shown_2 += &shown(world, &path, ' ', "").await?;
            shown_2.push_str(") WHEN 'text' THEN substr(json_extract(");
            shown_2 += &shown(world, &col, ' ', "").await?;
            shown_2.push_str(", ");
            shown_2 += &shown(world, &path, ' ', "").await?;
            shown_2.push_str("), 1, ");
            shown_2 += &shown(world, &max_str_expr, ' ', "").await?;
            shown_2.push_str(") END");
            Val::from(shown_2)
        })
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:_json_body_slice_expr`
fn json_body_slice_expr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let col = locals.take("col");
        let key = locals.take("key");
        let limit_expr = locals.take("limit_expr");
        let path = {
            let mut shown_1 = String::new();
            shown_1.push_str("'$.");
            shown_1 += &shown(world, &key, ' ', "").await?;
            shown_1.push_str("'");
            Val::from(shown_1)
        };
        if contains(world, &Val::tuple([text("stdout"), text("stderr")]), &key).await? {
            let other = if equal(world, &key, &text("stdout")).await? {
                text("'$.stderr'")
            } else {
                text("'$.stdout'")
            };
            let cap = {
                let mut shown_2 = String::new();
                shown_2.push_str("CASE WHEN json_type(");
                shown_2 += &shown(world, &col, ' ', "").await?;
                shown_2.push_str(", ");
                shown_2 += &shown(world, &other, ' ', "").await?;
                shown_2.push_str(") = 'text' THEN MAX(");
                shown_2 += &shown(world, &limit_expr, ' ', "").await?;
                shown_2.push_str(" / 2, 1) ELSE ");
                shown_2 += &shown(world, &limit_expr, ' ', "").await?;
                shown_2.push_str(" END");
                Val::from(shown_2)
            };
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("CASE WHEN json_type(");
                shown_3 += &shown(world, &col, ' ', "").await?;
                shown_3.push_str(", ");
                shown_3 += &shown(world, &path, ' ', "").await?;
                shown_3.push_str(") = 'text' THEN substr(json_extract(");
                shown_3 += &shown(world, &col, ' ', "").await?;
                shown_3.push_str(", ");
                shown_3 += &shown(world, &path, ' ', "").await?;
                shown_3.push_str("), 1, ");
                shown_3 += &shown(world, &cap, ' ', "").await?;
                shown_3.push_str(") END");
                Val::from(shown_3)
            });
        }
        Ok({
            let mut shown_4 = String::new();
            shown_4.push_str("CASE WHEN json_type(");
            shown_4 += &shown(world, &col, ' ', "").await?;
            shown_4.push_str(", ");
            shown_4 += &shown(world, &path, ' ', "").await?;
            shown_4.push_str(") = 'text' THEN substr(json_extract(");
            shown_4 += &shown(world, &col, ' ', "").await?;
            shown_4.push_str(", ");
            shown_4 += &shown(world, &path, ' ', "").await?;
            shown_4.push_str("), 1, ");
            shown_4 += &shown(world, &limit_expr, ' ', "").await?;
            shown_4.push_str(") END");
            Val::from(shown_4)
        })
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:_json_envelope_preview_sql`
fn json_envelope_preview_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        let limit_expr = locals.take("limit_expr");
        let col = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".content");
            Val::from(shown_1)
        };
        let tname = {
            let mut shown_2 = String::new();
            shown_2.push_str("COALESCE(");
            shown_2 += &shown(world, &alias, ' ', "").await?;
            shown_2.push_str(".tool_name, '')");
            Val::from(shown_2)
        };
        let branches = list(vec![]);
        let mut each_3 = Each::of(world, &world.look_up("persistence.sqlite.conversation._store.tool_preview:TOOL_PREVIEW_ENVELOPE_FAMILIES").await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
            let names = part_5;
            let body_keys = part_6;
            let scalar_keys = part_7;
            let pairs = world.call(&text(", "), "join", Args::new([list({ let mut all_8 = Vec::new();
all_8.extend(world.items(&world.iterator(&list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &body_keys).await?;
while let Some(thing_11) = each_10.next(world).await? {
let k = thing_11;
all_9.push({ let mut shown_12 = String::new();
shown_12.push_str("'");
shown_12 += &shown(world, &k, ' ', "").await?;
shown_12.push_str("', ");
shown_12 += &shown(world, &call(world, "persistence.sqlite.conversation._store.tool_preview:_json_body_slice_expr", Args::new([col.clone(), k.clone(), limit_expr.clone()])).await?, ' ', "").await?;
Val::from(shown_12) });
}
all_9 })).await?).await?);
all_8.push({ let mut shown_13 = String::new();
shown_13.push_str("'error', ");
shown_13 += &shown(world, &call(world, "persistence.sqlite.conversation._store.tool_preview:_json_scalar_expr", Args::new([col.clone(), text("error"), limit_expr.clone()])).await?, ' ', "").await?;
Val::from(shown_13) });
all_8.extend(world.items(&world.iterator(&list({ let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &scalar_keys).await?;
while let Some(thing_16) = each_15.next(world).await? {
let k = thing_16;
all_14.push({ let mut shown_17 = String::new();
shown_17.push_str("'");
shown_17 += &shown(world, &k, ' ', "").await?;
shown_17.push_str("', ");
shown_17 += &shown(world, &call(world, "persistence.sqlite.conversation._store.tool_preview:_json_scalar_expr", Args::new([col.clone(), k.clone(), text("256")])).await?, ' ', "").await?;
Val::from(shown_17) });
}
all_14 })).await?).await?);
all_8 })])).await?;
            let has_body = world
                .call(
                    &text(" OR "),
                    "join",
                    Args::new([list({
                        let mut all_18 = Vec::new();
                        let mut each_19 = Each::of(world, &body_keys).await?;
                        while let Some(thing_20) = each_19.next(world).await? {
                            let k = thing_20;
                            all_18.push({
                                let mut shown_21 = String::new();
                                shown_21.push_str("json_type(");
                                shown_21 += &shown(world, &col, ' ', "").await?;
                                shown_21.push_str(", '$.");
                                shown_21 += &shown(world, &k, ' ', "").await?;
                                shown_21.push_str("') = 'text'");
                                Val::from(shown_21)
                            });
                        }
                        all_18
                    })]),
                )
                .await?;
            world
                .call(
                    &branches,
                    "append",
                    Args::new([{
                        let mut shown_22 = String::new();
                        shown_22.push_str("WHEN ");
                        shown_22 += &shown(world, &tname, ' ', "").await?;
                        shown_22.push_str(" IN (");
                        shown_22 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([list({
                                        let mut all_23 = Vec::new();
                                        let mut each_24 = Each::of(world, &names).await?;
                                        while let Some(thing_25) = each_24.next(world).await? {
                                            let n = thing_25;
                                            all_23.push(
                                                call(
                                                    world,
                                                    "builtins:repr",
                                                    Args::new([n.clone()]),
                                                )
                                                .await?,
                                            );
                                        }
                                        all_23
                                    })]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_22.push_str(") AND substr(ltrim(");
                        shown_22 += &shown(world, &col, ' ', "").await?;
                        shown_22.push_str("), 1, 1) = '{' AND json_valid(");
                        shown_22 += &shown(world, &col, ' ', "").await?;
                        shown_22.push_str(") THEN CASE WHEN (");
                        shown_22 += &shown(world, &has_body, ' ', "").await?;
                        shown_22.push_str(") THEN json_patch('{}', json_object(");
                        shown_22 += &shown(world, &pairs, ' ', "").await?;
                        shown_22.push_str(")) ELSE substr(");
                        shown_22 += &shown(world, &col, ' ', "").await?;
                        shown_22.push_str(", 1, ");
                        shown_22 += &shown(world, &limit_expr, ' ', "").await?;
                        shown_22.push_str(") END ");
                        Val::from(shown_22)
                    }]),
                )
                .await?;
        }
        Ok({
            let mut shown_26 = String::new();
            shown_26.push_str("CASE ");
            shown_26 += &shown(
                world,
                &world
                    .call(&text(""), "join", Args::new([branches.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_26.push_str("ELSE substr(");
            shown_26 += &shown(world, &col, ' ', "").await?;
            shown_26.push_str(", 1, ");
            shown_26 += &shown(world, &limit_expr, ' ', "").await?;
            shown_26.push_str(") END");
            Val::from(shown_26)
        })
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:_id_variants_sql`
fn id_variants_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expr = locals.take("expr");
        let bar = {
            let mut shown_1 = String::new();
            shown_1.push_str("instr(");
            shown_1 += &shown(world, &expr, ' ', "").await?;
            shown_1.push_str(", '|')");
            Val::from(shown_1)
        };
        Ok(list(vec![
            expr.clone(),
            {
                let mut shown_2 = String::new();
                shown_2.push_str("CASE WHEN ");
                shown_2 += &shown(world, &bar, ' ', "").await?;
                shown_2.push_str(" > 0 THEN substr(");
                shown_2 += &shown(world, &expr, ' ', "").await?;
                shown_2.push_str(", 1, ");
                shown_2 += &shown(world, &bar, ' ', "").await?;
                shown_2.push_str(" - 1) END");
                Val::from(shown_2)
            },
            {
                let mut shown_3 = String::new();
                shown_3.push_str("CASE WHEN ");
                shown_3 += &shown(world, &bar, ' ', "").await?;
                shown_3.push_str(" > 0 THEN substr(");
                shown_3 += &shown(world, &expr, ' ', "").await?;
                shown_3.push_str(", ");
                shown_3 += &shown(world, &bar, ' ', "").await?;
                shown_3.push_str(" + 1) END");
                Val::from(shown_3)
            },
        ]))
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:_eligibility_sql`
fn eligibility_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let alias = locals.take("alias");
        let limit_expr = locals.take("limit_expr");
        let whole_names_sql = locals.take("whole_names_sql");
        let generic_names_sql = locals.take("generic_names_sql");
        let col = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &alias, ' ', "").await?;
            shown_1.push_str(".content");
            Val::from(shown_1)
        };
        let call_ids = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &Val::tuple([text("call_id"), text("id"), text("response_item_id")]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let key = thing_4;
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.conversation._store.tool_preview:_id_variants_sql",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("json_extract(_ad.tool_calls, _tc.fullkey || '.");
                            shown_7 += &shown(world, &key, ' ', "").await?;
                            shown_7.push_str("')");
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let v = thing_6;
                    all_2.push(v.clone());
                }
            }
            all_2
        });
        let issued_by_call = {
            let mut shown_8 = String::new();
            shown_8.push_str("EXISTS (SELECT 1 FROM json_each(json_array(");
            shown_8 += &shown(
                world,
                &world
                    .call(&text(", "), "join", Args::new([call_ids.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str(")) AS _cv JOIN json_each(json_array(");
            shown_8 += &shown(
                world,
                &world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([call(
                            world,
                            "persistence.sqlite.conversation._store.tool_preview:_id_variants_sql",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9 += &shown(world, &alias, ' ', "").await?;
                                shown_9.push_str(".tool_call_id");
                                Val::from(shown_9)
                            }]),
                        )
                        .await?]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str(")) AS _rv ON _cv.value = _rv.value WHERE _cv.value <> '')");
            Val::from(shown_8)
        };
        Ok({
            let mut shown_10 = String::new();
            shown_10.push_str("(");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".role = 'tool' AND typeof(");
            shown_10 += &shown(world, &col, ' ', "").await?;
            shown_10.push_str(") = 'text' AND length(");
            shown_10 += &shown(world, &col, ' ', "").await?;
            shown_10.push_str(") > ");
            shown_10 += &shown(world, &limit_expr, ' ', "").await?;
            shown_10.push_str(" AND substr(");
            shown_10 += &shown(world, &col, ' ', "").await?;
            shown_10.push_str(", 1, 6) != (char(0) || 'json:') AND COALESCE(");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".tool_name, '') NOT IN ('', ");
            shown_10 += &shown(world, &whole_names_sql, ' ', "").await?;
            shown_10.push_str(") AND instr(");
            shown_10 += &shown(world, &col, ' ', "").await?;
            shown_10.push_str(", 'MEDIA:') = 0 AND NOT (");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".tool_name = 'terminal' AND ");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".tool_call_id IS NOT NULL AND EXISTS (SELECT 1 FROM messages AS _ad WHERE _ad.id = (SELECT _ap.id FROM messages AS _ap WHERE _ap.session_id = ");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".session_id AND _ap.id < ");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".id AND _ap.role = 'assistant' ORDER BY _ap.id DESC LIMIT 1) AND _ad.tool_calls IS NOT NULL AND CASE WHEN _ad.tool_calls LIKE '%-p %chat%-q%Message from%' AND json_valid(_ad.tool_calls) THEN EXISTS (SELECT 1 FROM json_each(_ad.tool_calls) AS _tc WHERE ");
            shown_10 += &shown(world, &issued_by_call, ' ', "").await?;
            shown_10.push_str(
                " AND _tc.value LIKE '%-p %chat%-q%Message from%') ELSE 0 END)) AND NOT (COALESCE(",
            );
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".tool_name, '') NOT IN (");
            shown_10 += &shown(world, &generic_names_sql, ' ', "").await?;
            shown_10
                .push_str(") AND EXISTS (SELECT 1 FROM messages AS _pm WHERE _pm.session_id = ");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".session_id AND _pm.id > ");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".id AND _pm.id < COALESCE((SELECT _nu.id FROM messages AS _nu WHERE _nu.session_id = ");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".session_id AND _nu.id > ");
            shown_10 += &shown(world, &alias, ' ', "").await?;
            shown_10.push_str(".id AND _nu.role = 'user' ORDER BY _nu.id LIMIT 1), 9223372036854775807) AND _pm.role = 'assistant' AND _pm.content IS NOT NULL AND instr(_pm.content, 'MEDIA:') > 0)))");
            Val::from(shown_10)
        })
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:build_tool_preview_select`
fn build_tool_preview_select(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let alias = locals.take("alias");
        let limit = locals.take("limit");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        let named = locals.take("named");
        if (!is_same(
            &call(world, "builtins:type", Args::new([limit.clone()])).await?,
            &world.name("builtins:int")?,
        )) || (ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("tool_preview_chars must be a positive int")]),
                )
                .await?,
            )
            .await);
        }
        let whole_names = call(world, "builtins:tuple", Args::new([call(world, "builtins:sorted", Args::new([op(world, Op::Or, &world.look_up("persistence.sqlite.conversation._store.tool_preview:WHOLE_CARD_TOOL_NAMES").await?, &call(world, "builtins:frozenset", Args::new([extra_whole_tool_names.clone()])).await?).await?])).await?])).await?;
        let limit_expr = if world.is_true(&named).await? {
            text(":tp_limit")
        } else {
            call(world, "builtins:str", Args::new([limit.clone()])).await?
        };
        let mut whole_sql = Val::None;
        let mut generic_sql = Val::None;
        let mut elig = Val::None;
        let mut preview_expr = Val::None;
        let mut cols = Val::None;
        let mut name = Val::None;
        if world.is_true(&named).await? {
            let [part_1, part_2] = unpack(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.tool_preview:_sql_in_list",
                    Args::new([whole_names.clone()]).with("named_prefix", text("tp_whole")),
                )
                .await?,
            )
            .await?;
            whole_sql = part_1;
            let whole_params = part_2;
            let [part_3, part_4] = unpack(world, &call(world, "persistence.sqlite.conversation._store.tool_preview:_sql_in_list", Args::new([world.look_up("persistence.sqlite.conversation._store.tool_preview:GENERIC_LARGE_TEXT_TOOL_NAMES").await?]).with("named_prefix", text("tp_gen"))).await?).await?;
            generic_sql = part_3;
            let generic_params = part_4;
            if !(world
                .is_instance(&whole_params, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_instance(&generic_params, &world.name("builtins:dict")?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            let params_dict = {
                let new_5 = NewDict::default();
                new_5.put(text("tp_limit"), limit.clone());
                new_5.all(&whole_params, world).await?;
                new_5.all(&generic_params, world).await?;
                new_5.done()
            };
            elig = call(
                world,
                "persistence.sqlite.conversation._store.tool_preview:_eligibility_sql",
                Args::new([
                    alias.clone(),
                    limit_expr.clone(),
                    whole_sql.clone(),
                    generic_sql.clone(),
                ]),
            )
            .await?;
            preview_expr = call(
                world,
                "persistence.sqlite.conversation._store.tool_preview:_json_envelope_preview_sql",
                Args::new([alias.clone(), limit_expr.clone()]),
            )
            .await?;
            cols = list(vec![]);
            let mut each_6 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.tool_preview:_table_columns",
                    Args::new([conn.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                name = thing_7;
                if equal(world, &name, &text("content")).await? {
                    world
                        .call(
                            &cols,
                            "append",
                            Args::new([{
                                let mut shown_8 = String::new();
                                shown_8.push_str("CASE WHEN ");
                                shown_8 += &shown(world, &elig, ' ', "").await?;
                                shown_8.push_str(" THEN ");
                                shown_8 += &shown(world, &preview_expr, ' ', "").await?;
                                shown_8.push_str(" ELSE ");
                                shown_8 += &shown(world, &alias, ' ', "").await?;
                                shown_8.push_str(".content END AS content");
                                Val::from(shown_8)
                            }]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &cols,
                            "append",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9 += &shown(world, &alias, ' ', "").await?;
                                shown_9.push_str(".");
                                shown_9 += &shown(world, &name, ' ', "").await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?;
                }
            }
            world
                .call(
                    &cols,
                    "extend",
                    Args::new([list(vec![
                        {
                            let mut shown_10 = String::new();
                            shown_10.push_str("CASE WHEN ");
                            shown_10 += &shown(world, &elig, ' ', "").await?;
                            shown_10.push_str(" THEN 1 ELSE 0 END AS _content_truncated");
                            Val::from(shown_10)
                        },
                        {
                            let mut shown_11 = String::new();
                            shown_11.push_str("CASE WHEN ");
                            shown_11 += &shown(world, &elig, ' ', "").await?;
                            shown_11.push_str(" THEN length(CAST(");
                            shown_11 += &shown(world, &alias, ' ', "").await?;
                            shown_11.push_str(".content AS BLOB)) ELSE NULL END AS _content_bytes");
                            Val::from(shown_11)
                        },
                        {
                            let mut shown_12 = String::new();
                            shown_12.push_str("CASE WHEN ");
                            shown_12 += &shown(world, &elig, ' ', "").await?;
                            shown_12.push_str(" THEN length(");
                            shown_12 += &shown(world, &alias, ' ', "").await?;
                            shown_12.push_str(".content) ELSE NULL END AS _content_chars");
                            Val::from(shown_12)
                        },
                    ])]),
                )
                .await?;
            return Ok(Val::tuple([
                world
                    .call(&text(", "), "join", Args::new([cols.clone()]))
                    .await?,
                params_dict.clone(),
            ]));
        }
        let [part_13, part_14] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.tool_preview:_sql_in_list",
                Args::new([whole_names.clone()]).with("named_prefix", Val::None),
            )
            .await?,
        )
        .await?;
        whole_sql = part_13;
        let whole_list = part_14;
        let [part_15, part_16] = unpack(world, &call(world, "persistence.sqlite.conversation._store.tool_preview:_sql_in_list", Args::new([world.look_up("persistence.sqlite.conversation._store.tool_preview:GENERIC_LARGE_TEXT_TOOL_NAMES").await?]).with("named_prefix", Val::None)).await?).await?;
        generic_sql = part_15;
        let generic_list = part_16;
        if !(world
            .is_instance(&whole_list, &world.name("builtins:list")?)
            .await?
            && world
                .is_instance(&generic_list, &world.name("builtins:list")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        elig = call(
            world,
            "persistence.sqlite.conversation._store.tool_preview:_eligibility_sql",
            Args::new([
                alias.clone(),
                limit_expr.clone(),
                whole_sql.clone(),
                generic_sql.clone(),
            ]),
        )
        .await?;
        let elig_params = list({
            let mut all_17 = Vec::new();
            all_17.extend(world.items(&whole_list).await?);
            all_17.extend(world.items(&generic_list).await?);
            all_17
        });
        preview_expr = call(
            world,
            "persistence.sqlite.conversation._store.tool_preview:_json_envelope_preview_sql",
            Args::new([alias.clone(), limit_expr.clone()]),
        )
        .await?;
        cols = list(vec![]);
        let pos_params = list(vec![]);
        let mut each_18 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.tool_preview:_table_columns",
                Args::new([conn.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_19) = each_18.next(world).await? {
            name = thing_19;
            if equal(world, &name, &text("content")).await? {
                world
                    .call(
                        &cols,
                        "append",
                        Args::new([{
                            let mut shown_20 = String::new();
                            shown_20.push_str("CASE WHEN ");
                            shown_20 += &shown(world, &elig, ' ', "").await?;
                            shown_20.push_str(" THEN ");
                            shown_20 += &shown(world, &preview_expr, ' ', "").await?;
                            shown_20.push_str(" ELSE ");
                            shown_20 += &shown(world, &alias, ' ', "").await?;
                            shown_20.push_str(".content END AS content");
                            Val::from(shown_20)
                        }]),
                    )
                    .await?;
                world
                    .call(&pos_params, "extend", Args::new([elig_params.clone()]))
                    .await?;
            } else {
                world
                    .call(
                        &cols,
                        "append",
                        Args::new([{
                            let mut shown_21 = String::new();
                            shown_21 += &shown(world, &alias, ' ', "").await?;
                            shown_21.push_str(".");
                            shown_21 += &shown(world, &name, ' ', "").await?;
                            Val::from(shown_21)
                        }]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &cols,
                "append",
                Args::new([{
                    let mut shown_22 = String::new();
                    shown_22.push_str("CASE WHEN ");
                    shown_22 += &shown(world, &elig, ' ', "").await?;
                    shown_22.push_str(" THEN 1 ELSE 0 END AS _content_truncated");
                    Val::from(shown_22)
                }]),
            )
            .await?;
        world
            .call(&pos_params, "extend", Args::new([elig_params.clone()]))
            .await?;
        world
            .call(
                &cols,
                "append",
                Args::new([{
                    let mut shown_23 = String::new();
                    shown_23.push_str("CASE WHEN ");
                    shown_23 += &shown(world, &elig, ' ', "").await?;
                    shown_23.push_str(" THEN length(CAST(");
                    shown_23 += &shown(world, &alias, ' ', "").await?;
                    shown_23.push_str(".content AS BLOB)) ELSE NULL END AS _content_bytes");
                    Val::from(shown_23)
                }]),
            )
            .await?;
        world
            .call(&pos_params, "extend", Args::new([elig_params.clone()]))
            .await?;
        world
            .call(
                &cols,
                "append",
                Args::new([{
                    let mut shown_24 = String::new();
                    shown_24.push_str("CASE WHEN ");
                    shown_24 += &shown(world, &elig, ' ', "").await?;
                    shown_24.push_str(" THEN length(");
                    shown_24 += &shown(world, &alias, ' ', "").await?;
                    shown_24.push_str(".content) ELSE NULL END AS _content_chars");
                    Val::from(shown_24)
                }]),
            )
            .await?;
        world
            .call(&pos_params, "extend", Args::new([elig_params.clone()]))
            .await?;
        Ok(Val::tuple([
            world
                .call(&text(", "), "join", Args::new([cols.clone()]))
                .await?,
            pos_params.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:fetch_rows_by_ids_with_preview`
fn fetch_rows_by_ids_with_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row_ids = locals.take("row_ids");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        if !world.is_true(&row_ids).await? {
            return Ok(list(vec![]));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.tool_preview:build_tool_preview_select",
                Args::new([conn.clone(), text("messages")])
                    .with("limit", tool_preview_chars.clone())
                    .with("extra_whole_tool_names", extra_whole_tool_names.clone()),
            )
            .await?,
        )
        .await?;
        let cols_sql = part_1;
        let preview_params = part_2;
        let selected = NewDict::default().done();
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([row_ids.clone()])).await?,
                    Val::Int(900),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let start = thing_4;
            let chunk = item(
                world,
                &row_ids,
                &slice(
                    world,
                    start.clone(),
                    op(world, Op::Add, &start, &Val::Int(900)).await?,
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
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &chunk).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let _unused = thing_7;
                            all_5.push(text("?"));
                        }
                        all_5
                    })]),
                )
                .await?;
            world
                .call(
                    &selected,
                    "update",
                    Args::new([{
                        let new_8 = NewDict::default();
                        let mut each_9 = Each::of(
                            world,
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        {
                                            let mut shown_11 = String::new();
                                            shown_11.push_str("SELECT ");
                                            shown_11 += &shown(world, &cols_sql, ' ', "").await?;
                                            shown_11.push_str(" FROM messages WHERE id IN (");
                                            shown_11 +=
                                                &shown(world, &placeholders, ' ', "").await?;
                                            shown_11.push_str(")");
                                            Val::from(shown_11)
                                        },
                                        list({
                                            let mut all_12 = Vec::new();
                                            all_12.extend(world.items(&preview_params).await?);
                                            all_12.extend(world.items(&chunk).await?);
                                            all_12
                                        }),
                                    ]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let row = thing_10;
                            new_8.put(item(world, &row, &text("id")).await?, row.clone());
                        }
                        new_8.done()
                    }]),
                )
                .await?;
        }
        Ok(list({
            let mut all_13 = Vec::new();
            let mut each_14 = Each::of(world, &row_ids).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let row_id = thing_15;
                if !(contains(world, &selected, &row_id).await?) {
                    continue;
                }
                all_13.push(item(world, &selected, &row_id).await?);
            }
            all_13
        }))
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:read_plain_rows_with_preview`
fn read_plain_rows_with_preview(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let active_clause = locals.take("active_clause");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let latest = locals.take("latest");
        let after_id = locals.take("after_id");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        let before_id = locals.take("before_id");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.tool_preview:build_tool_preview_select",
                Args::new([conn.clone(), text("messages")])
                    .with("limit", tool_preview_chars.clone())
                    .with("extra_whole_tool_names", extra_whole_tool_names.clone()),
            )
            .await?,
        )
        .await?;
        let cols_sql = part_1;
        let preview_params = part_2;
        let mut bound_clause = text("");
        let bound_params = list(vec![]);
        if !after_id.is_none() {
            bound_clause = text(" AND id > ?");
            world
                .call(&bound_params, "append", Args::new([after_id.clone()]))
                .await?;
        } else if !before_id.is_none() {
            bound_clause = text(" AND id < ?");
            world
                .call(&bound_params, "append", Args::new([before_id.clone()]))
                .await?;
        }
        let mut sql = {
            let mut shown_3 = String::new();
            shown_3.push_str("SELECT ");
            shown_3 += &shown(world, &cols_sql, ' ', "").await?;
            shown_3.push_str(" FROM messages WHERE session_id = ?");
            shown_3 += &shown(world, &active_clause, ' ', "").await?;
            shown_3 += &shown(world, &bound_clause, ' ', "").await?;
            shown_3.push_str(" ORDER BY id ");
            shown_3 += &shown(
                world,
                &if world.is_true(&latest).await? {
                    text("DESC")
                } else {
                    text("ASC")
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        };
        let params = list({
            let mut all_4 = Vec::new();
            all_4.extend(world.items(&preview_params).await?);
            all_4.push(session_id.clone());
            all_4.extend(world.items(&bound_params).await?);
            all_4
        });
        if !limit.is_none() || world.is_true(&offset).await? {
            sql = change(world, Op::Add, &sql, &text(" LIMIT ? OFFSET ?")).await?;
            world
                .call(
                    &params,
                    "extend",
                    Args::new([list(vec![
                        if limit.is_none() {
                            Val::Int(-1)
                        } else {
                            limit.clone()
                        },
                        offset.clone(),
                    ])]),
                )
                .await?;
        }
        world
            .call(
                &world
                    .call(&conn, "execute", Args::new([sql.clone(), params.clone()]))
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite.conversation._store.tool_preview:get_display_message`
fn get_display_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let message_id = locals.take("message_id");
        let include_ancestors = locals.take("include_ancestors");
        let resume_lineage_ids = world
            .look_up("persistence.sqlite.conversation._store.messages:_resume_lineage_ids")
            .await?;
        let row_to_message_dict = world
            .look_up("persistence.sqlite.conversation._store.messages:_row_to_message_dict")
            .await?;
        let display_active_clause = world
            .look_up("persistence.sqlite.conversation._store.messages_sql:_DISPLAY_ACTIVE_CLAUSE")
            .await?;
        let display_visible_sql = world
            .look_up("persistence.sqlite.conversation._store.messages_sql:DISPLAY_VISIBLE_SQL")
            .await?;
        if !world.is_true(&session_id).await?
            || (!is_same(
                &call(world, "builtins:type", Args::new([message_id.clone()])).await?,
                &world.name("builtins:int")?,
            ))
            || (ordered(world, &message_id, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::None);
        }
        let session_ids = if world.is_true(&include_ancestors).await? {
            world
                .call(
                    &resume_lineage_ids,
                    "__call__",
                    Args::new([holder.clone(), session_id.clone()]),
                )
                .await?
        } else {
            list(vec![session_id.clone()])
        };
        if !world.is_true(&session_ids).await? {
            return Ok(Val::None);
        }
        let placeholders = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &session_ids).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await?;
        let row = world
            .call(
                &holder,
                "_read_one",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("SELECT * FROM messages WHERE id = ? AND session_id IN (");
                        shown_4 += &shown(world, &placeholders, ' ', "").await?;
                        shown_4.push_str(")");
                        shown_4 += &shown(world, &display_active_clause, ' ', "").await?;
                        shown_4 += &shown(world, &display_visible_sql, ' ', "").await?;
                        Val::from(shown_4)
                    },
                    list({
                        let mut all_5 = Vec::new();
                        all_5.push(message_id.clone());
                        all_5.extend(world.items(&session_ids).await?);
                        all_5
                    }),
                ]),
            )
            .await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        world
            .call(
                &row_to_message_dict,
                "__call__",
                Args::new([holder.clone(), row.clone()])
                    .with("warn_context", text("get_display_message"))
                    .with("summary_flag", Val::Bool(true)),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.tool_preview:_sql_in_list",
        sql_in_list
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:_table_columns",
        table_columns
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:_json_scalar_expr",
        json_scalar_expr
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:_json_body_slice_expr",
        json_body_slice_expr
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:_json_envelope_preview_sql",
        json_envelope_preview_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:_id_variants_sql",
        id_variants_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:_eligibility_sql",
        eligibility_sql
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:build_tool_preview_select",
        build_tool_preview_select
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:fetch_rows_by_ids_with_preview",
        fetch_rows_by_ids_with_preview
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:read_plain_rows_with_preview",
        read_plain_rows_with_preview
    ),
    code!(
        "persistence.sqlite.conversation._store.tool_preview:get_display_message",
        get_display_message
    ),
];
