//! `persistence.sqlite.housekeeping.maintenance` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.housekeeping.maintenance:_group_lineage_batches`
fn group_lineage_batches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_ids = locals.take("session_ids");
        let conversations = locals.take("conversations");
        let parents = locals.take("parents");
        let batch_size = locals.take("batch_size");
        let limit = if batch_size.is_none() {
            world
                .look_up("persistence.sqlite.housekeeping.maintenance:_PRUNE_TX_BATCH")
                .await?
        } else {
            batch_size.clone()
        };
        let candidate_set = call(world, "builtins:set", Args::new([session_ids.clone()])).await?;
        let uf = Shared::of({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &session_ids).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let sid_2 = thing_3;
                new_1.put(sid_2.clone(), sid_2.clone());
            }
            new_1.done()
        });
        let find = Shared::of(world.closure(
            "persistence.sqlite.housekeeping.maintenance:_group_lineage_batches.<locals>.find",
            &[],
            group_lineage_batches_find,
            vec![Param {
                name: "x",
                kind: "",
                default: None,
            }],
            &[("uf", &uf)],
        ));
        let union = world.closure(
            "persistence.sqlite.housekeeping.maintenance:_group_lineage_batches.<locals>.union",
            &[],
            group_lineage_batches_union,
            vec![
                Param {
                    name: "a",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "b",
                    kind: "",
                    default: None,
                },
            ],
            &[("find", &find), ("uf", &uf)],
        );
        let seen_conversations = call(world, "builtins:set", Args::default()).await?;
        let mut sid = Val::None;
        let mut present = Val::None;
        let mut member = Val::None;
        let mut parent_id = Val::None;
        let mut each_4 = Each::of(world, &session_ids).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            sid = thing_5;
            let whole = world
                .call(&conversations, "get", Args::new([sid.clone()]))
                .await?;
            if !whole.is_none()
                && (!contains(
                    world,
                    &seen_conversations,
                    &call(world, "builtins:id", Args::new([whole.clone()])).await?,
                )
                .await?)
            {
                world
                    .call(
                        &seen_conversations,
                        "add",
                        Args::new([call(world, "builtins:id", Args::new([whole.clone()])).await?]),
                    )
                    .await?;
                present = list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &whole).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let member_2 = thing_8;
                        if !(contains(world, &candidate_set, &member_2).await?) {
                            continue;
                        }
                        all_6.push(member_2.clone());
                    }
                    all_6
                });
                let mut each_9 = Each::of(
                    world,
                    &item(
                        world,
                        &present,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    member = thing_10;
                    world
                        .call(
                            &union,
                            "__call__",
                            Args::new([item(world, &present, &Val::Int(0)).await?, member.clone()]),
                        )
                        .await?;
                }
            }
            if world.is_true(&parents).await? {
                parent_id = world
                    .call(&parents, "get", Args::new([sid.clone()]))
                    .await?;
                if world.is_true(&parent_id).await?
                    && (contains(world, &candidate_set, &parent_id).await?)
                {
                    world
                        .call(
                            &union,
                            "__call__",
                            Args::new([sid.clone(), parent_id.clone()]),
                        )
                        .await?;
                }
            }
        }
        let groups = NewDict::default().done();
        let mut each_11 = Each::of(world, &session_ids).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            sid = thing_12;
            world
                .call(
                    &world
                        .call(
                            &groups,
                            "setdefault",
                            Args::new([
                                world
                                    .call(&find.get(), "__call__", Args::new([sid.clone()]))
                                    .await?,
                                list(vec![]),
                            ]),
                        )
                        .await?,
                    "append",
                    Args::new([sid.clone()]),
                )
                .await?;
        }
        let batches = list(vec![]);
        let mut current = list(vec![]);
        let mut each_13 = Each::of(
            world,
            &world.call(&groups, "values", Args::default()).await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let unit = thing_14;
            if world.is_true(&current).await?
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &call(world, "builtins:len", Args::new([current.clone()])).await?,
                        &call(world, "builtins:len", Args::new([unit.clone()])).await?,
                    )
                    .await?,
                    &limit,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world
                    .call(&batches, "append", Args::new([current.clone()]))
                    .await?;
                current = list(vec![]);
            }
            world
                .call(&current, "extend", Args::new([unit.clone()]))
                .await?;
        }
        if world.is_true(&current).await? {
            world
                .call(&batches, "append", Args::new([current.clone()]))
                .await?;
        }
        Ok(batches.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_group_lineage_batches.<locals>.find`
fn group_lineage_batches_find(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut x = locals.take("x");
        let uf = locals.shared("uf");
        while !equal(world, &item(world, &uf.get(), &x).await?, &x).await? {
            let new_1 = item(world, &uf.get(), &item(world, &uf.get(), &x).await?).await?;
            put_item(world, &uf.get(), &x, new_1).await?;
            x = item(world, &uf.get(), &x).await?;
        }
        Ok(x.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_group_lineage_batches.<locals>.union`
fn group_lineage_batches_union(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let b = locals.take("b");
        let find = locals.shared("find");
        let uf = locals.shared("uf");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&find.get(), "__call__", Args::new([a.clone()]))
                    .await?,
                world
                    .call(&find.get(), "__call__", Args::new([b.clone()]))
                    .await?,
            ]),
        )
        .await?;
        let ra = part_1;
        let rb = part_2;
        if !equal(world, &ra, &rb).await? {
            let new_3 = ra.clone();
            put_item(world, &uf.get(), &rb, new_3).await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_continuation_parents`
fn continuation_parents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let candidate_ids = locals.take("candidate_ids");
        if !world.is_true(&candidate_ids).await? {
            return Ok(NewDict::default().done());
        }
        let edges = NewDict::default().done();
        let mut child_id = Val::None;
        let mut parent_id = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_id_chunks",
                Args::new([candidate_ids.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let chunk = thing_2;
            let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("SELECT c.id, p.id FROM sessions c JOIN sessions p ON p.id = c.parent_session_id WHERE c.id IN (");
shown_3 += &shown(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_3.push_str(") AND ");
shown_3 += &shown(world, &world.look_up("persistence.sqlite.housekeeping.maintenance:_CONTINUATION_EDGE_SQL").await?, ' ', "").await?;
Val::from(shown_3) }, chunk.clone()])).await?, "fetchall", Args::default()).await?;
            let mut each_4 = Each::of(world, &rows).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                child_id = part_6;
                parent_id = part_7;
                put_item(world, &edges, &child_id, parent_id.clone()).await?;
            }
        }
        Ok(edges.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_drop_parents_with_surviving_continuations`
fn drop_parents_with_surviving_continuations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let candidate_ids = locals.take("candidate_ids");
        if !world.is_true(&candidate_ids).await? {
            return Ok(list(vec![]));
        }
        let payload = call(
            world,
            "json:dumps",
            Args::new([call(world, "builtins:list", Args::new([candidate_ids.clone()])).await?]),
        )
        .await?;
        let kept = set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("WITH RECURSIVE cand(id) AS (SELECT value FROM json_each(?1)), kept(id) AS (  SELECT p.id FROM sessions c JOIN sessions p ON p.id = c.parent_session_id  WHERE p.id IN (SELECT id FROM cand) AND ");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.housekeeping.maintenance:_CONTINUATION_EDGE_SQL").await?, ' ', "").await?;
shown_4.push_str("   AND c.id NOT IN (SELECT id FROM cand)   UNION   SELECT p.id FROM kept k JOIN sessions c ON c.id = k.id   JOIN sessions p ON p.id = c.parent_session_id  WHERE p.id IN (SELECT id FROM cand) AND ");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.housekeeping.maintenance:_CONTINUATION_EDGE_SQL").await?, ' ', "").await?;
shown_4.push_str(") SELECT id FROM kept");
Val::from(shown_4) }, Val::tuple([payload.clone()])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let row = thing_3;
all_1.push(item(world, &row, &Val::Int(0)).await?);
}
all_1 }).await?;
        if !world.is_true(&kept).await? {
            return call(world, "builtins:list", Args::new([candidate_ids.clone()])).await;
        }
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &candidate_ids).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let sid = thing_7;
                if !(!contains(world, &kept, &sid).await?) {
                    continue;
                }
                all_5.push(sid.clone());
            }
            all_5
        }))
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_select_matching_ids`
fn select_matching_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let batch = locals.take("batch");
        let sql_template = locals.take("sql_template");
        let extra_params = locals.take("extra_params");
        let matched = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_id_chunks",
                Args::new([batch.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let chunk = thing_2;
            let rows = world.call(&world.call(&conn, "execute", Args::new([world.call(&sql_template, "format", Args::default().with("ph", call(world, "persistence.sqlite.housekeeping.maintenance:_placeholders", Args::new([chunk.clone()])).await?)).await?, Val::tuple({ let mut all_3 = Vec::new();
all_3.extend(world.items(&chunk).await?);
all_3.extend(world.items(&extra_params).await?);
all_3 })])).await?, "fetchall", Args::default()).await?;
            world
                .call(
                    &matched,
                    "extend",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &rows).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let row = thing_6;
                            all_4.push(item(world, &row, &Val::Int(0)).await?);
                        }
                        all_4
                    })]),
                )
                .await?;
        }
        Ok(matched.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_prune_progress`
fn prune_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let removed_ids = locals.take("removed_ids");
        let mut done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if world.is_true(&removed_ids).await? {
                        let new_6 = call(
                            world,
                            "builtins:tuple",
                            Args::new([list({
                                let mut all_3 = Vec::new();
                                let mut each_4 = Each::of(world, &removed_ids).await?;
                                while let Some(thing_5) = each_4.next(world).await? {
                                    let sid = thing_5;
                                    all_3.push(
                                        call(
                                            world,
                                            "persistence.sqlite.housekeeping.maintenance:SessionId",
                                            Args::new([sid.clone()]),
                                        )
                                        .await?,
                                    );
                                }
                                all_3
                            })]),
                        )
                        .await?;
                        put_item(
                            world,
                            &world.get(&exc, "__dict__").await?,
                            &text("committed_ids"),
                            new_6,
                        )
                        .await?;
                    }
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_id_chunks`
fn id_chunks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut ids = locals.take("ids");
        let size = locals.take("size");
        ids = call(world, "builtins:list", Args::new([ids.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([ids.clone()])).await?,
                    size.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let start = thing_2;
            locals
                .give(
                    item(
                        world,
                        &ids,
                        &slice(
                            world,
                            start.clone(),
                            op(world, Op::Add, &start, &size).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_placeholders`
fn placeholders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::new([
                                if world
                                    .is_instance(&items, &world.name("builtins:int")?)
                                    .await?
                                {
                                    items.clone()
                                } else {
                                    call(world, "builtins:len", Args::new([items.clone()])).await?
                                },
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let _unused = thing_3;
                        all_1.push(text("?"));
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_escape_like`
fn escape_like(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(&text_, "replace", Args::new([text("\\"), text("\\\\")]))
                            .await?,
                        "replace",
                        Args::new([text("%"), text("\\%")]),
                    )
                    .await?,
                "replace",
                Args::new([text("_"), text("\\_")]),
            )
            .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_like`
fn like(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("%");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.housekeeping.maintenance:_escape_like",
                    Args::new([world.call(&value, "lower", Args::default()).await?]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("%");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_cwd_prefix_filter`
fn cwd_prefix_filter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_cwd_prefix_clause",
                Args::new([value.clone()]),
            )
            .await?,
        )
        .await?;
        let clause = part_1;
        let params = part_2;
        Ok(Val::tuple([
            list(vec![clause.clone()]),
            call(world, "builtins:list", Args::new([params.clone()])).await?,
        ]))
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_one`
fn one(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let clause = locals.shared("clause");
        let conv = locals.shared("conv");
        Ok(world.closure(
            "persistence.sqlite.housekeeping.maintenance:_one.<locals>.<lambda>",
            &[],
            one_lambda,
            vec![Param {
                name: "v",
                kind: "",
                default: None,
            }],
            &[("clause", &clause), ("conv", &conv)],
        ))
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_one.<locals>.<lambda>`
fn one_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        let clause = locals.shared("clause");
        let conv = locals.shared("conv");
        Ok(Val::tuple([
            list(vec![clause.get()]),
            list(vec![if world.is_true(&conv.get()).await? {
                world
                    .call(&conv.get(), "__call__", Args::new([v.clone()]))
                    .await?
            } else {
                v.clone()
            }]),
        ]))
    })
}

/// `persistence.sqlite.housekeeping.maintenance:<lambda>:225`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok(Val::tuple([
            list(vec![
                op(
                    world,
                    Op::Add,
                    &world
                        .look_up("persistence.sqlite.housekeeping.maintenance:_LAST_ACTIVE_SQL")
                        .await?,
                    &text(" < ?"),
                )
                .await?,
                text("(COALESCE(s.end_reason, '') != 'startup_orphan_reap' OR s.ended_at < ?)"),
            ]),
            list(vec![v.clone(), v.clone()]),
        ]))
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_continued_ancestors_sql`
fn continued_ancestors_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidates_where = locals.take("candidates_where");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("WITH RECURSIVE kept(id) AS ( SELECT p.id FROM sessions c JOIN sessions p ON p.id = c.parent_session_id WHERE ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.housekeeping.maintenance:_CONTINUATION_EDGE_SQL")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" AND NOT EXISTS (SELECT 1 FROM sessions s WHERE s.id = c.id AND ");
            shown_1 += &shown(world, &candidates_where, ' ', "").await?;
            shown_1.push_str(") UNION SELECT p.id FROM kept k JOIN sessions c ON c.id = k.id JOIN sessions p ON p.id = c.parent_session_id WHERE ");
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.housekeeping.maintenance:_CONTINUATION_EDGE_SQL")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(") SELECT id FROM kept");
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_prune_filter_where`
fn prune_filter_where(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let archived = locals.take("archived");
        let include_pinned = locals.take("include_pinned");
        let lineage_tips_only = locals.take("lineage_tips_only");
        let include_open = locals.take("include_open");
        let filters = locals.take("filters");
        let unknown_ = op(
            world,
            Op::Sub,
            &call(world, "builtins:set", Args::new([filters.clone()])).await?,
            &world
                .look_up("persistence.sqlite.housekeeping.maintenance:_PRUNE_FILTER_NAMES")
                .await?,
        )
        .await?;
        if world.is_true(&unknown_).await? {
            return Err(raised(world, &call(world, "builtins:TypeError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SessionMaintenanceMixin._prune_filter_where() got an unexpected keyword argument ");
shown_1 += &shown(world, &call(world, "builtins:min", Args::new([unknown_.clone()])).await?, 'r', "").await?;
Val::from(shown_1) }])).await?).await);
        }
        let clauses = if world.is_true(&include_open).await? {
            list(vec![])
        } else {
            list(vec![text("s.ended_at IS NOT NULL")])
        };
        if world.is_true(&lineage_tips_only).await? {
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([text("COALESCE(s.end_reason, '') <> 'compression'")]),
                )
                .await?;
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([text("COALESCE(s.title, '') <> 'Bot Chat'")]),
                )
                .await?;
        }
        let params = list(vec![]);
        let mut new_clauses = Val::None;
        let mut new_params = Val::None;
        let mut each_2 = Each::of(
            world,
            &world
                .look_up("persistence.sqlite.housekeeping.maintenance:_PRUNE_FILTERS")
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
            let name = part_4;
            let applies = part_5;
            let build = part_6;
            let value = world
                .call(&filters, "get", Args::new([name.clone()]))
                .await?;
            if world
                .is_true(&if equal(world, &applies, &text("notnone")).await? {
                    Val::Bool(!value.is_none())
                } else {
                    call(world, "builtins:bool", Args::new([value.clone()])).await?
                })
                .await?
            {
                let [part_7, part_8] = unpack(
                    world,
                    &world
                        .call(&build, "__call__", Args::new([value.clone()]))
                        .await?,
                )
                .await?;
                new_clauses = part_7;
                new_params = part_8;
                world
                    .call(&clauses, "extend", Args::new([new_clauses.clone()]))
                    .await?;
                world
                    .call(&params, "extend", Args::new([new_params.clone()]))
                    .await?;
            }
        }
        if world
            .is_instance(&archived, &world.name("builtins:bool")?)
            .await?
        {
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("s.archived = ");
                        shown_9 += &shown(
                            world,
                            &call(world, "builtins:int", Args::new([archived.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?;
        }
        if !world.is_true(&include_pinned).await? {
            world
                .call(
                    &clauses,
                    "append",
                    Args::new([call(
                        world,
                        "persistence.sqlite.housekeeping.maintenance:_not_pinned_sql",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(Val::tuple([
            world
                .call(&text(" AND "), "join", Args::new([clauses.clone()]))
                .await?,
            params.clone(),
        ]))
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_prune_where`
fn prune_where(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let older_than_days = locals.take("older_than_days");
        let source = locals.take("source");
        let filters = locals.take("filters");
        let whole_lineages = locals.take("whole_lineages");
        if !older_than_days.is_none()
            && (world
                .call(&filters, "get", Args::new([text("last_active_before")]))
                .await?
                .is_none())
            && (world
                .call(&filters, "get", Args::new([text("started_before")]))
                .await?
                .is_none())
        {
            if ordered(
                world,
                &older_than_days,
                &Val::Int(0),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("older_than_days must be >= 0, got ");
shown_1 += &shown(world, &older_than_days, 'r', "").await?;
shown_1.push_str(": a negative retention builds a future cutoff that matches every ended session.");
Val::from(shown_1) }])).await?).await);
            }
            put_item(
                world,
                &filters,
                &text("last_active_before"),
                op(
                    world,
                    Op::Sub,
                    &call(world, "time:time", Args::default()).await?,
                    &op(world, Op::Mul, &older_than_days, &Val::Int(86_400)).await?,
                )
                .await?,
            )
            .await?;
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_prune_filter_where",
                Args::default()
                    .with("source", source.clone())
                    .all_named(&filters, world)
                    .await?,
            )
            .await?,
        )
        .await?;
        let where_ = part_2;
        let params = part_3;
        if !world.is_true(&whole_lineages).await? {
            return Ok(Val::tuple([where_.clone(), params.clone()]));
        }
        Ok(Val::tuple([
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &where_, ' ', "").await?;
                shown_4.push_str(" AND s.id NOT IN (");
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.housekeeping.maintenance:_continued_ancestors_sql",
                        Args::new([where_.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(")");
                Val::from(shown_4)
            },
            list({
                let mut all_5 = Vec::new();
                all_5.extend(world.items(&params).await?);
                all_5.extend(world.items(&params).await?);
                all_5
            }),
        ]))
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_row_bytes_sql`
fn row_bytes_sql(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let cols = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &holder,
                        "_read_all",
                        Args::new([text("PRAGMA table_info(messages)"), list(vec![])]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !(contains(
                    world,
                    &set(world, vec![text("TEXT"), text("BLOB"), text("")]).await?,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([item(world, &r, &Val::Int(2)).await?]),
                            )
                            .await?,
                            "upper",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(item(world, &r, &Val::Int(1)).await?);
            }
            all_1
        });
        Ok({
            let first_4 = world
                .call(
                    &text(" + "),
                    "join",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &cols).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let c = thing_7;
                            all_5.push({
                                let mut shown_8 = String::new();
                                shown_8.push_str("COALESCE(LENGTH(CAST(m.\"");
                                shown_8 += &shown(world, &c, ' ', "").await?;
                                shown_8.push_str("\" AS BLOB)), 0)");
                                Val::from(shown_8)
                            });
                        }
                        all_5
                    })]),
                )
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                text("0")
            }
        })
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_inside_tree`
fn inside_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worktree_path = locals.take("worktree_path");
        let key = Shared::of(world.closure(
            "persistence.sqlite.housekeeping.maintenance:_inside_tree.<locals>.key",
            &[],
            inside_tree_key,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[],
        ));
        let roots = Shared::of(
            set(
                world,
                vec![
                    world
                        .call(
                            &key.get(),
                            "__call__",
                            Args::new([call(
                                world,
                                "persistence.sqlite.housekeeping.maintenance:Path",
                                Args::new([worktree_path.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    world
                        .call(
                            &key.get(),
                            "__call__",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "persistence.sqlite.housekeeping.maintenance:Path",
                                        Args::new([worktree_path.clone()]),
                                    )
                                    .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                ],
            )
            .await?,
        );
        let inside = world.closure(
            "persistence.sqlite.housekeeping.maintenance:_inside_tree.<locals>.inside",
            &[],
            inside_tree_inside,
            vec![Param {
                name: "cwd",
                kind: "",
                default: None,
            }],
            &[("key", &key), ("roots", &roots)],
        );
        Ok(inside.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_inside_tree.<locals>.key`
fn inside_tree_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "posixpath:normcase",
                            Args::new([
                                call(world, "builtins:str", Args::new([value.clone()])).await?
                            ]),
                        )
                        .await?,
                        "replace",
                        Args::new([text("\\"), text("/")]),
                    )
                    .await?,
                "rstrip",
                Args::new([text("/")]),
            )
            .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_inside_tree.<locals>.inside`
fn inside_tree_inside(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        let key = locals.shared("key");
        let roots = locals.shared("roots");
        call(
            world,
            "builtins:int",
            Args::new([{
                let first_5 = call(world, "builtins:bool", Args::new([cwd.clone()])).await?;
                if world.is_true(&first_5).await? {
                    Val::Bool({
                        let mut found_1 = false;
                        let mut each_3 = Each::of(world, &roots.get()).await?;
                        'search_2: while let Some(thing_4) = each_3.next(world).await? {
                            let r = thing_4;
                            if (equal(
                                world,
                                &world
                                    .call(&key.get(), "__call__", Args::new([cwd.clone()]))
                                    .await?,
                                &r,
                            )
                            .await?)
                                || world
                                    .is_true(
                                        &world
                                            .call(
                                                &world
                                                    .call(
                                                        &key.get(),
                                                        "__call__",
                                                        Args::new([cwd.clone()]),
                                                    )
                                                    .await?,
                                                "startswith",
                                                Args::new([
                                                    op(world, Op::Add, &r, &text("/")).await?
                                                ]),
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
                    })
                } else {
                    first_5
                }
            }]),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.__init__`
fn sqlite_session_maintenance_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_sessions`
fn sqlite_session_maintenance_prune_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let older_than_days = locals.take("older_than_days");
        let source = locals.take("source");
        let criteria = locals.take("criteria");
        let exclude_active_write_guards = locals.shared("exclude_active_write_guards");
        let media_root = locals.shared("media_root");
        let filters = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:asdict",
            Args::new([criteria.clone()]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&filters, "get", Args::new([text("include_open")]))
                    .await?,
            )
            .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("prune_sessions() never deletes open sessions: include_open is archive-only")])).await?).await);
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_prune_where",
                Args::new([older_than_days.clone(), source.clone(), filters.clone()])
                    .with("whole_lineages", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        let where_ = Shared::of(part_1);
        let where_params = Shared::of(part_2);
        let removed_ids = list(vec![]);
        let mut incomplete = Val::Bool(false);
        let scope_3 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_prune_progress",
            Args::new([removed_ids.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
let scope_5 = call(world, "persistence.sqlite.housekeeping.maintenance:translated", Args::default()).await?;
enter(world, &scope_5).await?;
let done_6 = block(async {
let holder = Shared::of(world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?);
let mut candidate_ids = Val::None;
let mut parents = Val::None;
let mut conversations = Val::None;
let scope_7 = world.call(&holder.get(), "_read_ctx", Args::default()).await?;
let entered_9 = enter(world, &scope_7).await?;
let done_8 = block(async {
let rconn = entered_9;
let rows = world.call(&world.call(&rconn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("SELECT s.id FROM sessions s WHERE ");
shown_10 += &shown(world, &where_.get(), ' ', "").await?;
Val::from(shown_10) }, where_params.get()])).await?, "fetchall", Args::default()).await?;
candidate_ids = call(world, "builtins:sorted", Args::new([set(world, { let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &rows).await?;
while let Some(thing_13) = each_12.next(world).await? {
let row = thing_13;
all_11.push(item(world, &row, &text("id")).await?);
}
all_11 }).await?])).await?;
parents = call(world, "persistence.sqlite.housekeeping.maintenance:_continuation_parents", Args::new([rconn.clone(), candidate_ids.clone()])).await?;
conversations = if world.is_true(&candidate_ids).await? { item(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_local_conversations", Args::new([rconn.clone()])).await?, &Val::Int(0)).await? } else { NewDict::default().done() };
Ok(Flow::Next)
}).await;
leave(world, &scope_7, done_8).await?;
let batches = call(world, "persistence.sqlite.housekeeping.maintenance:_group_lineage_batches", Args::new([candidate_ids.clone(), conversations.clone()]).with("parents", parents.clone())).await?;
let mut exc = Val::None;
let mut done_14 = block(async {
let mut each_15 = Each::of(world, &batches).await?;
while let Some(thing_16) = each_15.next(world).await? {
let batch = thing_16;
let do_batch = world.closure("persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_sessions.<locals>._do_batch", &[], sqlite_session_maintenance_prune_sessions_do_batch, vec![Param { name: "conn", kind: "", default: None }, Param { name: "_batch", kind: "", default: Some(batch.clone()) }], &[("exclude_active_write_guards", &exclude_active_write_guards), ("holder", &holder), ("media_root", &media_root), ("where", &where_), ("where_params", &where_params)]);
world.call(&removed_ids, "extend", Args::new([world.call(&holder.get(), "_execute_write", Args::new([do_batch.clone()])).await?])).await?;
}
Ok(Flow::Next)
}).await;
if let Err(error_17) = &done_14 {
let error_17 = error_17.clone();
if takes(world, &error_17, &world.look_up("sqlite3:OperationalError").await?).await? {
exc = Val::from(error_17.clone());
done_14 = block(async {
if !world.is_true(&removed_ids).await? || !(world.is_true(&call(world, "persistence.sqlite.housekeeping.maintenance:is_sqlite_lock_error", Args::new([exc.clone()])).await?).await?) {
return Err(error_17.clone());
}
incomplete = Val::Bool(true);
world.call(&world.look_up("persistence.sqlite.housekeeping.maintenance:logger").await?, "warning", Args::new([text("prune_sessions stopped early after %d committed deletes due to lock contention"), call(world, "builtins:len", Args::new([removed_ids.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
}
}
done_14?;
let do_cleanup = world.closure("persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_sessions.<locals>._do_cleanup", &[], sqlite_session_maintenance_prune_sessions_do_cleanup, vec![Param { name: "conn", kind: "", default: None }], &[]);
let mut done_18 = block(async {
world.call(&holder.get(), "_execute_write", Args::new([do_cleanup.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_19) = &done_18 {
let error_19 = error_19.clone();
if takes(world, &error_19, &world.look_up("sqlite3:OperationalError").await?).await? {
exc = Val::from(error_19.clone());
done_18 = block(async {
if !world.is_true(&removed_ids).await? || !(world.is_true(&call(world, "persistence.sqlite.housekeeping.maintenance:is_sqlite_lock_error", Args::new([exc.clone()])).await?).await?) {
return Err(error_19.clone());
}
incomplete = Val::Bool(true);
world.call(&world.look_up("persistence.sqlite.housekeeping.maintenance:logger").await?, "warning", Args::new([text("prune_sessions deferred post-delete cleanup after %d committed deletes"), call(world, "builtins:len", Args::new([removed_ids.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
}
}
done_18?;
Ok(Flow::Next)
}).await;
leave(world, &scope_5, done_6).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_3, done_4).await?;
        call(
            world,
            "persistence.sqlite.housekeeping.maintenance:PruneResult",
            Args::default()
                .with(
                    "count",
                    call(world, "builtins:len", Args::new([removed_ids.clone()])).await?,
                )
                .with(
                    "deleted_ids",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_20 = Vec::new();
                            let mut each_21 = Each::of(world, &removed_ids).await?;
                            while let Some(thing_22) = each_21.next(world).await? {
                                let sid = thing_22;
                                all_20.push(
                                    call(
                                        world,
                                        "persistence.sqlite.housekeeping.maintenance:SessionId",
                                        Args::new([sid.clone()]),
                                    )
                                    .await?,
                                );
                            }
                            all_20
                        })]),
                    )
                    .await?,
                )
                .with("incomplete", incomplete.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_sessions.<locals>._do_batch`
fn sqlite_session_maintenance_prune_sessions_do_batch(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let batch = locals.take("_batch");
        let exclude_active_write_guards = locals.shared("exclude_active_write_guards");
        let holder = locals.shared("holder");
        let media_root = locals.shared("media_root");
        let where_ = locals.shared("where");
        let where_params = locals.shared("where_params");
        let mut ids = call(
            world,
            "builtins:set",
            Args::new([call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_select_matching_ids",
                Args::new([
                    conn.clone(),
                    batch.clone(),
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("SELECT s.id FROM sessions s WHERE s.id IN ({ph}) AND (");
                        shown_1 += &shown(world, &where_.get(), ' ', "").await?;
                        shown_1.push_str(")");
                        Val::from(shown_1)
                    },
                    call(world, "builtins:tuple", Args::new([where_params.get()])).await?,
                ]),
            )
            .await?]),
        )
        .await?;
        if world.is_true(&exclude_active_write_guards.get()).await? {
            ids = change(
                world,
                Op::Sub,
                &ids,
                &call(
                    world,
                    "persistence.sqlite.housekeeping.maintenance:_guarded_ids",
                    Args::new([holder.get(), conn.clone(), ids.clone()]),
                )
                .await?,
            )
            .await?;
        }
        if !world.is_true(&ids).await? {
            return Ok(list(vec![]));
        }
        let retired = call(world, "persistence.sqlite.housekeeping.maintenance:retire_prunable", Args::new([conn.clone(), call(world, "builtins:sorted", Args::new([ids.clone()])).await?]).with("media_root", media_root.get()).with("filter_quiet", world.look_up("persistence.sqlite.housekeeping.maintenance:_drop_parents_with_surviving_continuations").await?)).await?;
        if !world.is_true(&retired).await? {
            return Ok(list(vec![]));
        }
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_id_chunks",
                Args::new([retired.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let chunk = thing_3;
            let ph = call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_placeholders",
                Args::new([chunk.clone()]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id IN (");
shown_4 += &shown(world, &ph, ' ', "").await?;
shown_4.push_str(")");
Val::from(shown_4) }, chunk.clone()])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("DELETE FROM messages WHERE session_id IN (");
                            shown_5 += &shown(world, &ph, ' ', "").await?;
                            shown_5.push_str(")");
                            Val::from(shown_5)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str("DELETE FROM sessions WHERE id IN (");
                            shown_6 += &shown(world, &ph, ' ', "").await?;
                            shown_6.push_str(")");
                            Val::from(shown_6)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
        }
        Ok(retired.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_sessions.<locals>._do_cleanup`
fn sqlite_session_maintenance_prune_sessions_do_cleanup(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        call(
            world,
            "persistence.sqlite.housekeeping.maintenance:prune_retired_tombstones",
            Args::new([conn.clone()]),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_delete_unreferenced_system_prompts",
            Args::new([conn.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_empty_ghost_sessions`
fn sqlite_session_maintenance_prune_empty_ghost_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let media_root = locals.shared("media_root");
        let cutoff = Shared::of(
            op(
                world,
                Op::Sub,
                &call(world, "time:time", Args::default()).await?,
                &Val::Int(86_400),
            )
            .await?,
        );
        let removed_ids = list(vec![]);
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_prune_progress",
            Args::new([removed_ids.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = call(world, "persistence.sqlite.housekeeping.maintenance:translated", Args::default()).await?;
enter(world, &scope_3).await?;
let done_4 = block(async {
let holder = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
let mut candidate_ids = Val::None;
let mut parents = Val::None;
let mut conversations = Val::None;
let scope_5 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_7 = enter(world, &scope_5).await?;
let done_6 = block(async {
let rconn = entered_7;
candidate_ids = list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.call(&world.call(&rconn, "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("SELECT id FROM sessions WHERE ");
shown_11 += &shown(world, &world.look_up("persistence.sqlite.housekeeping.maintenance:_GHOST_PREDICATE").await?, ' ', "").await?;
Val::from(shown_11) }, Val::tuple([cutoff.get()])])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let r = thing_10;
all_8.push(item(world, &r, &Val::Int(0)).await?);
}
all_8 });
parents = call(world, "persistence.sqlite.housekeeping.maintenance:_continuation_parents", Args::new([rconn.clone(), candidate_ids.clone()])).await?;
conversations = if world.is_true(&candidate_ids).await? { item(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_local_conversations", Args::new([rconn.clone()])).await?, &Val::Int(0)).await? } else { NewDict::default().done() };
Ok(Flow::Next)
}).await;
leave(world, &scope_5, done_6).await?;
let mut exc = Val::None;
let mut done_12 = block(async {
let mut each_13 = Each::of(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_group_lineage_batches", Args::new([candidate_ids.clone(), conversations.clone()]).with("parents", parents.clone())).await?).await?;
while let Some(thing_14) = each_13.next(world).await? {
let batch = thing_14;
let do_batch = world.closure("persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_empty_ghost_sessions.<locals>._do_batch", &[], sqlite_session_maintenance_prune_empty_ghost_sessions_do_batch, vec![Param { name: "conn", kind: "", default: None }, Param { name: "_batch", kind: "", default: Some(batch.clone()) }], &[("cutoff", &cutoff), ("media_root", &media_root)]);
world.call(&removed_ids, "extend", Args::new([world.call(&holder, "_execute_write", Args::new([do_batch.clone()])).await?])).await?;
}
Ok(Flow::Next)
}).await;
if let Err(error_15) = &done_12 {
let error_15 = error_15.clone();
if takes(world, &error_15, &world.look_up("sqlite3:OperationalError").await?).await? {
exc = Val::from(error_15.clone());
done_12 = block(async {
if !world.is_true(&removed_ids).await? || !(world.is_true(&call(world, "persistence.sqlite.housekeeping.maintenance:is_sqlite_lock_error", Args::new([exc.clone()])).await?).await?) {
return Err(error_15.clone());
}
world.call(&world.look_up("persistence.sqlite.housekeeping.maintenance:logger").await?, "warning", Args::new([text("prune_empty_ghost_sessions stopped early after %d committed deletes"), call(world, "builtins:len", Args::new([removed_ids.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
}
}
done_12?;
if world.is_true(&removed_ids).await? {
let mut done_16 = block(async {
world.call(&holder, "_execute_write", Args::new([world.look_up("persistence.sqlite.housekeeping.maintenance:_delete_unreferenced_system_prompts").await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_17) = &done_16 {
let error_17 = error_17.clone();
if takes(world, &error_17, &world.look_up("sqlite3:OperationalError").await?).await? {
exc = Val::from(error_17.clone());
done_16 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite.housekeeping.maintenance:is_sqlite_lock_error", Args::new([exc.clone()])).await?).await?) {
return Err(error_17.clone());
}
world.call(&world.look_up("persistence.sqlite.housekeeping.maintenance:logger").await?, "warning", Args::new([text("prune_empty_ghost_sessions deferred prompt cleanup after %d deletes"), call(world, "builtins:len", Args::new([removed_ids.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
}
}
done_16?;
}
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_18 = Vec::new();
                let mut each_19 = Each::of(world, &removed_ids).await?;
                while let Some(thing_20) = each_19.next(world).await? {
                    let sid = thing_20;
                    all_18.push(
                        call(
                            world,
                            "persistence.sqlite.housekeeping.maintenance:SessionId",
                            Args::new([sid.clone()]),
                        )
                        .await?,
                    );
                }
                all_18
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_empty_ghost_sessions.<locals>._do_batch`
fn sqlite_session_maintenance_prune_empty_ghost_sessions_do_batch(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let batch = locals.take("_batch");
        let cutoff = locals.shared("cutoff");
        let media_root = locals.shared("media_root");
        let still_empty = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_select_matching_ids",
            Args::new([
                conn.clone(),
                batch.clone(),
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("SELECT id FROM sessions WHERE id IN ({ph}) AND ");
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("persistence.sqlite.housekeeping.maintenance:_GHOST_PREDICATE")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                },
                Val::tuple([cutoff.get()]),
            ]),
        )
        .await?;
        if !world.is_true(&still_empty).await? {
            return Ok(list(vec![]));
        }
        let retired = call(world, "persistence.sqlite.housekeeping.maintenance:retire_prunable", Args::new([conn.clone(), still_empty.clone()]).with("media_root", media_root.get()).with("filter_quiet", world.look_up("persistence.sqlite.housekeeping.maintenance:_drop_parents_with_surviving_continuations").await?)).await?;
        if !world.is_true(&retired).await? {
            return Ok(list(vec![]));
        }
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_id_chunks",
                Args::new([retired.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let chunk = thing_3;
            let cph = call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_placeholders",
                Args::new([chunk.clone()]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id IN (");
shown_4 += &shown(world, &cph, ' ', "").await?;
shown_4.push_str(")");
Val::from(shown_4) }, chunk.clone()])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("DELETE FROM sessions WHERE id IN (");
                            shown_5 += &shown(world, &cph, ' ', "").await?;
                            shown_5.push_str(")");
                            Val::from(shown_5)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
        }
        Ok(retired.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_stale_open_empty_sessions`
fn sqlite_session_maintenance_prune_stale_open_empty_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let media_root = locals.shared("media_root");
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &world
                .call(
                    &world
                        .look_up(
                            "persistence.sqlite.housekeeping.maintenance:STALE_OPEN_EMPTY_MIN_AGE",
                        )
                        .await?,
                    "total_seconds",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        let srcs = world
            .look_up("persistence.sqlite.housekeeping.maintenance:STALE_OPEN_EMPTY_SOURCES")
            .await?;
        let removed_ids = list(vec![]);
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_prune_progress",
            Args::new([removed_ids.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = call(world, "persistence.sqlite.housekeeping.maintenance:translated", Args::default()).await?;
enter(world, &scope_3).await?;
let done_4 = block(async {
let holder = Shared::of(world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?);
let stale_predicate = Shared::of({ let mut shown_5 = String::new();
shown_5.push_str("ended_at IS NULL AND ");
shown_5 += &shown(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_not_pinned_sql", Args::new([text("sessions")])).await?, ' ', "").await?;
shown_5.push_str(" AND title IS NULL AND source IN (");
shown_5 += &shown(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_placeholders", Args::new([srcs.clone()])).await?, ' ', "").await?;
shown_5.push_str(") AND started_at < ? AND ");
shown_5 += &shown(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_sql_session_last_active", Args::new([text("sessions")])).await?, ' ', "").await?;
shown_5.push_str(" < ? AND NOT EXISTS (SELECT 1 FROM messages WHERE messages.session_id = sessions.id)");
Val::from(shown_5) });
let stale_params = Shared::of(Val::tuple({ let mut all_6 = Vec::new();
all_6.extend(world.items(&srcs).await?);
all_6.push(cutoff.clone());
all_6.push(cutoff.clone());
all_6 }));
let mut candidate_ids = Val::None;
let mut parents = Val::None;
let mut conversations = Val::None;
let scope_7 = world.call(&holder.get(), "_read_ctx", Args::default()).await?;
let entered_9 = enter(world, &scope_7).await?;
let done_8 = block(async {
let rconn = entered_9;
candidate_ids = list({ let mut all_10 = Vec::new();
let mut each_11 = Each::of(world, &world.call(&world.call(&rconn, "execute", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("SELECT id FROM sessions WHERE ");
shown_13 += &shown(world, &stale_predicate.get(), ' ', "").await?;
Val::from(shown_13) }, stale_params.get()])).await?, "fetchall", Args::default()).await?).await?;
while let Some(thing_12) = each_11.next(world).await? {
let r = thing_12;
all_10.push(item(world, &r, &Val::Int(0)).await?);
}
all_10 });
parents = call(world, "persistence.sqlite.housekeeping.maintenance:_continuation_parents", Args::new([rconn.clone(), candidate_ids.clone()])).await?;
conversations = if world.is_true(&candidate_ids).await? { item(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_local_conversations", Args::new([rconn.clone()])).await?, &Val::Int(0)).await? } else { NewDict::default().done() };
Ok(Flow::Next)
}).await;
leave(world, &scope_7, done_8).await?;
let mut exc = Val::None;
let mut done_14 = block(async {
let mut each_15 = Each::of(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_group_lineage_batches", Args::new([candidate_ids.clone(), conversations.clone()]).with("parents", parents.clone())).await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
let batch = thing_16;
let do_batch = world.closure("persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_stale_open_empty_sessions.<locals>._do_batch", &[], sqlite_session_maintenance_prune_stale_open_empty_sessions_do_batch, vec![Param { name: "conn", kind: "", default: None }, Param { name: "_batch", kind: "", default: Some(batch.clone()) }], &[("holder", &holder), ("media_root", &media_root), ("stale_params", &stale_params), ("stale_predicate", &stale_predicate)]);
world.call(&removed_ids, "extend", Args::new([world.call(&holder.get(), "_execute_write", Args::new([do_batch.clone()])).await?])).await?;
}
Ok(Flow::Next)
}).await;
if let Err(error_17) = &done_14 {
let error_17 = error_17.clone();
if takes(world, &error_17, &world.look_up("sqlite3:OperationalError").await?).await? {
exc = Val::from(error_17.clone());
done_14 = block(async {
if !world.is_true(&removed_ids).await? || !(world.is_true(&call(world, "persistence.sqlite.housekeeping.maintenance:is_sqlite_lock_error", Args::new([exc.clone()])).await?).await?) {
return Err(error_17.clone());
}
world.call(&world.look_up("persistence.sqlite.housekeeping.maintenance:logger").await?, "warning", Args::new([text("prune_stale_open_empty_sessions stopped early after %d committed deletes"), call(world, "builtins:len", Args::new([removed_ids.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
}
}
done_14?;
if world.is_true(&removed_ids).await? {
let mut done_18 = block(async {
world.call(&holder.get(), "_execute_write", Args::new([world.look_up("persistence.sqlite.housekeeping.maintenance:_delete_unreferenced_system_prompts").await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_19) = &done_18 {
let error_19 = error_19.clone();
if takes(world, &error_19, &world.look_up("sqlite3:OperationalError").await?).await? {
exc = Val::from(error_19.clone());
done_18 = block(async {
if !(world.is_true(&call(world, "persistence.sqlite.housekeeping.maintenance:is_sqlite_lock_error", Args::new([exc.clone()])).await?).await?) {
return Err(error_19.clone());
}
world.call(&world.look_up("persistence.sqlite.housekeeping.maintenance:logger").await?, "warning", Args::new([text("prune_stale_open_empty_sessions deferred prompt cleanup after %d deletes"), call(world, "builtins:len", Args::new([removed_ids.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
}
}
done_18?;
}
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_20 = Vec::new();
                let mut each_21 = Each::of(world, &removed_ids).await?;
                while let Some(thing_22) = each_21.next(world).await? {
                    let sid = thing_22;
                    all_20.push(
                        call(
                            world,
                            "persistence.sqlite.housekeeping.maintenance:SessionId",
                            Args::new([sid.clone()]),
                        )
                        .await?,
                    );
                }
                all_20
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_stale_open_empty_sessions.<locals>._do_batch`
fn sqlite_session_maintenance_prune_stale_open_empty_sessions_do_batch(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let batch = locals.take("_batch");
        let holder = locals.shared("holder");
        let media_root = locals.shared("media_root");
        let stale_params = locals.shared("stale_params");
        let stale_predicate = locals.shared("stale_predicate");
        let still_stale = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_select_matching_ids",
            Args::new([
                conn.clone(),
                batch.clone(),
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("SELECT id FROM sessions WHERE id IN ({ph}) AND ");
                    shown_1 += &shown(world, &stale_predicate.get(), ' ', "").await?;
                    Val::from(shown_1)
                },
                stale_params.get(),
            ]),
        )
        .await?;
        if !world.is_true(&still_stale).await? {
            return Ok(list(vec![]));
        }
        let ids = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &still_stale).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let sid = thing_4;
                if !(!(world
                    .is_true(
                        &call(
                            world,
                            "persistence.sqlite.housekeeping.maintenance:_write_guards_reject",
                            Args::new([holder.get(), conn.clone(), sid.clone()]),
                        )
                        .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_2.push(sid.clone());
            }
            all_2
        });
        let retired = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:retire_prunable",
            Args::new([conn.clone(), ids.clone()]).with("media_root", media_root.get()),
        )
        .await?;
        if !world.is_true(&retired).await? {
            return Ok(list(vec![]));
        }
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_id_chunks",
                Args::new([retired.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let chunk = thing_6;
            let cph = call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_placeholders",
                Args::new([chunk.clone()]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id IN (");
shown_7 += &shown(world, &cph, ' ', "").await?;
shown_7.push_str(")");
Val::from(shown_7) }, chunk.clone()])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        {
                            let mut shown_8 = String::new();
                            shown_8.push_str("DELETE FROM sessions WHERE id IN (");
                            shown_8 += &shown(world, &cph, ' ', "").await?;
                            shown_8.push_str(")");
                            Val::from(shown_8)
                        },
                        chunk.clone(),
                    ]),
                )
                .await?;
        }
        Ok(retired.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.sweep_orphaned_sessions`
fn sqlite_session_maintenance_sweep_orphaned_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let max_idle_seconds = locals.take("max_idle_seconds");
        let sources = locals.take("sources");
        let exclude_ids = locals.shared("exclude_ids");
        let exclude_pinned = locals.take("exclude_pinned");
        let heartbeat_staleness_seconds = locals.take("heartbeat_staleness_seconds");
        let heartbeat_ownership_grace_seconds = locals.take("heartbeat_ownership_grace_seconds");
        let respect_gateway_heartbeats = locals.take("respect_gateway_heartbeats");
        let srcs = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &sources).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let s = thing_3;
                    if !world.is_true(&s).await? {
                        continue;
                    }
                    all_1.push(s.clone());
                }
                all_1
            })]),
        )
        .await?;
        if (ordered(
            world,
            &max_idle_seconds,
            &Val::Int(0),
            std::cmp::Ordering::is_le,
        )
        .await?)
            || !world.is_true(&srcs).await?
        {
            return Ok(Val::tuple([]));
        }
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                heartbeat_staleness_seconds.clone(),
                heartbeat_ownership_grace_seconds.clone(),
            ]),
        )
        .await?;
        let mut hb_staleness = part_4;
        let mut hb_grace = part_5;
        if !(world.is_true(&hb_staleness).await?
            && (ordered(
                world,
                &hb_staleness,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?))
        {
            hb_staleness = op(world, Op::Mul, &max_idle_seconds, &Val::Int(2)).await?;
        }
        if !(!hb_grace.is_none()
            && (ordered(world, &hb_grace, &Val::Int(0), std::cmp::Ordering::is_ge).await?))
        {
            hb_grace = hb_staleness.clone();
        }
        let mut now = Val::None;
        let cutoff = op(
            world,
            Op::Sub,
            &{
                now = call(world, "time:time", Args::default()).await?;
                now.clone()
            },
            &max_idle_seconds,
        )
        .await?;
        let pin_scope = if world.is_true(&exclude_pinned).await? {
            {
                let mut shown_6 = String::new();
                shown_6.push_str(" AND ");
                shown_6 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.housekeeping.maintenance:_not_pinned_sql",
                        Args::new([text("sessions")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_6)
            }
        } else {
            text("")
        };
        let mut orphan_predicate = {
            let mut shown_7 = String::new();
            shown_7.push_str("started_at < ? AND ");
            shown_7 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.housekeeping.maintenance:_sql_session_last_active",
                    Args::new([text("sessions")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str(" < ?");
            Val::from(shown_7)
        };
        let mut heartbeat_params = Val::tuple([]);
        if world.is_true(&respect_gateway_heartbeats).await? {
            orphan_predicate = change(world, Op::Add, &orphan_predicate, &text(" AND NOT EXISTS (SELECT 1 FROM gateway_heartbeats h WHERE h.last_heartbeat >= ? AND h.started_at <= sessions.started_at + ?)")).await?;
            heartbeat_params = Val::tuple([
                op(world, Op::Sub, &now, &hb_staleness).await?,
                hb_grace.clone(),
            ]);
        }
        let scope_sql = Shared::of({
            let mut shown_8 = String::new();
            shown_8.push_str(" AND source IN (");
            shown_8 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.housekeeping.maintenance:_placeholders",
                    Args::new([srcs.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_8.push_str(")");
            shown_8 += &shown(world, &pin_scope, ' ', "").await?;
            shown_8.push_str(" AND ");
            shown_8 += &shown(world, &orphan_predicate, ' ', "").await?;
            Val::from(shown_8)
        });
        let scope_params = Shared::of(Val::tuple({
            let mut all_9 = Vec::new();
            all_9.extend(world.items(&srcs).await?);
            all_9.push(cutoff.clone());
            all_9.push(cutoff.clone());
            all_9.extend(world.items(&heartbeat_params).await?);
            all_9
        }));
        let holder = Shared::of(Val::None);
        let do_ = world.closure("persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.sweep_orphaned_sessions.<locals>._do", &[], sqlite_session_maintenance_sweep_orphaned_sessions_do, vec![Param { name: "conn", kind: "", default: None }], &[("exclude_ids", &exclude_ids), ("holder", &holder), ("scope_params", &scope_params), ("scope_sql", &scope_sql)]);
        let scope_10 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_10).await?;
        let done_11 = block(async {
            holder.set(
                world
                    .call(
                        &world.get(&this, "_store").await?,
                        "holder",
                        Args::default(),
                    )
                    .await?,
            );
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_12 = Vec::new();
                        let mut each_13 = Each::of(world, &{
                            let first_15 = world
                                .call(&holder.get(), "_execute_write", Args::new([do_.clone()]))
                                .await?;
                            if world.is_true(&first_15).await? {
                                first_15
                            } else {
                                list(vec![])
                            }
                        })
                        .await?;
                        while let Some(thing_14) = each_13.next(world).await? {
                            let sid = thing_14;
                            all_12.push(
                                call(
                                    world,
                                    "persistence.sqlite.housekeeping.maintenance:SessionId",
                                    Args::new([sid.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_12
                    })]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_10, done_11).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.sweep_orphaned_sessions.<locals>._do`
fn sqlite_session_maintenance_sweep_orphaned_sessions_do(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let exclude_ids = locals.shared("exclude_ids");
        let holder = locals.shared("holder");
        let scope_params = locals.shared("scope_params");
        let scope_sql = locals.shared("scope_sql");
        let rows = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str("SELECT id FROM sessions WHERE ended_at IS NULL");
                                shown_1 += &shown(world, &scope_sql.get(), ' ', "").await?;
                                Val::from(shown_1)
                            },
                            scope_params.get(),
                        ]),
                    )
                    .await?,
                "fetchall",
                Args::default(),
            )
            .await?;
        let excluded = set(world, {
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &exclude_ids.get()).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let x = thing_4;
                if !world.is_true(&x).await? {
                    continue;
                }
                all_2.push(call(world, "builtins:str", Args::new([x.clone()])).await?);
            }
            all_2
        })
        .await?;
        let victims = list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(world, &rows).await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let row = thing_10;
                            all_8.push(
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([item(world, &row, &text("id")).await?]),
                                )
                                .await?,
                            );
                        }
                        all_8
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let sid = thing_7;
                if !((!contains(world, &excluded, &sid).await?)
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "persistence.sqlite.housekeeping.maintenance:_write_guards_reject",
                                Args::new([holder.get(), conn.clone(), sid.clone()]),
                            )
                            .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_5.push(sid.clone());
            }
            all_5
        });
        if !world.is_true(&victims).await? {
            return Ok(list(vec![]));
        }
        world.call(&conn, "execute", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("UPDATE sessions SET ended_at = ?, end_reason = 'startup_orphan_reap' WHERE id IN (");
shown_11 += &shown(world, &call(world, "persistence.sqlite.housekeeping.maintenance:_placeholders", Args::new([victims.clone()])).await?, ' ', "").await?;
shown_11.push_str(") AND ended_at IS NULL");
shown_11 += &shown(world, &scope_sql.get(), ' ', "").await?;
Val::from(shown_11) }, Val::tuple({ let mut all_12 = Vec::new();
all_12.push(call(world, "time:time", Args::default()).await?);
all_12.extend(world.items(&victims).await?);
all_12.extend(world.items(&scope_params.get()).await?);
all_12 })])).await?;
        Ok(victims.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.compact_settled_results`
fn sqlite_session_maintenance_compact_settled_results(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
let scope_3 = world.call(&holder, "_read_ctx", Args::default()).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
if !(world.is_true(&call(world, "persistence.sqlite.housekeeping.maintenance:settled_results_due", Args::new([conn.clone()])).await?).await?) {
return Ok(Flow::Return(Val::Int(0)));
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
return Ok(Flow::Return(world.call(&holder, "_execute_write", Args::new([world.look_up("persistence.sqlite.housekeeping.maintenance:compact_settled_results").await?])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.list_prune_candidates`
fn sqlite_session_maintenance_list_prune_candidates(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let older_than_days = locals.take("older_than_days");
        let source = locals.take("source");
        let criteria = locals.take("criteria");
        let whole_lineages = locals.take("whole_lineages");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_prune_where",
                Args::new([
                    older_than_days.clone(),
                    source.clone(),
                    call(
                        world,
                        "persistence.sqlite.housekeeping.maintenance:asdict",
                        Args::new([criteria.clone()]),
                    )
                    .await?,
                ])
                .with("whole_lineages", whole_lineages.clone()),
            )
            .await?,
        )
        .await?;
        let where_ = part_1;
        let params = part_2;
        let mut rows = Val::None;
        let scope_3 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
rows = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_all", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("SELECT s.id, s.source, s.title, s.model, s.started_at,\n                           ");
shown_5 += &shown(world, &world.look_up("persistence.sqlite.housekeeping.maintenance:_LAST_ACTIVE_SQL").await?, ' ', "").await?;
shown_5.push_str(" AS last_active,\n                           s.ended_at, s.message_count, s.archived\n                    FROM sessions s WHERE ");
shown_5 += &shown(world, &where_, ' ', "").await?;
shown_5.push_str("\n                    ORDER BY last_active ASC, s.started_at ASC");
Val::from(shown_5) }, params.clone()])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_3, done_4).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(world, &rows).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let row = thing_8;
                    all_6.push(
                        call(
                            world,
                            "persistence.sqlite.housekeeping.maintenance:PruneCandidate",
                            Args::default()
                                .with(
                                    "session_id",
                                    call(
                                        world,
                                        "persistence.sqlite.housekeeping.maintenance:SessionId",
                                        Args::new([item(world, &row, &text("id")).await?]),
                                    )
                                    .await?,
                                )
                                .with("source", item(world, &row, &text("source")).await?)
                                .with("title", item(world, &row, &text("title")).await?)
                                .with("model", item(world, &row, &text("model")).await?)
                                .with("started_at", item(world, &row, &text("started_at")).await?)
                                .with(
                                    "last_active",
                                    item(world, &row, &text("last_active")).await?,
                                )
                                .with("ended_at", item(world, &row, &text("ended_at")).await?)
                                .with(
                                    "message_count",
                                    item(world, &row, &text("message_count")).await?,
                                )
                                .with("archived", item(world, &row, &text("archived")).await?),
                        )
                        .await?,
                    );
                }
                all_6
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.count_prune_matches`
fn sqlite_session_maintenance_count_prune_matches(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let older_than_days = locals.take("older_than_days");
        let source = locals.take("source");
        let criteria = locals.take("criteria");
        let pinned_only = locals.take("pinned_only");
        let filters = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:asdict",
            Args::new([criteria.clone()]),
        )
        .await?;
        if world.is_true(&pinned_only).await? {
            put_item(world, &filters, &text("include_pinned"), Val::Bool(true)).await?;
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_prune_where",
                Args::new([older_than_days.clone(), source.clone(), filters.clone()]),
            )
            .await?,
        )
        .await?;
        let mut where_ = part_1;
        let params = part_2;
        if world.is_true(&pinned_only).await? {
            where_ = change(
                world,
                Op::Add,
                &where_,
                &text(" AND COALESCE(s.pinned, 0) = 1"),
            )
            .await?;
        }
        let scope_3 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let row = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_one",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str("SELECT COUNT(*) FROM sessions s WHERE ");
                            shown_5 += &shown(world, &where_, ' ', "").await?;
                            Val::from(shown_5)
                        },
                        params.clone(),
                    ]),
                )
                .await?;
            return Ok(Flow::Return(if !row.is_none() {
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
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.count_open_prune_matches`
fn sqlite_session_maintenance_count_open_prune_matches(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let older_than_days = locals.take("older_than_days");
        let source = locals.take("source");
        let criteria = locals.take("criteria");
        let filters = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:asdict",
            Args::new([criteria.clone()]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&filters, "get", Args::new([text("include_open")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Int(0));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_prune_where",
                Args::new([older_than_days.clone(), source.clone(), filters.clone()]),
            )
            .await?,
        )
        .await?;
        let where_ = part_1;
        let params = part_2;
        let ended_guard = text("s.ended_at IS NOT NULL");
        if !(world
            .is_true(
                &world
                    .call(&where_, "startswith", Args::new([ended_guard.clone()]))
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("prune filter lost its ended-session safety guard")]),
                )
                .await?,
            )
            .await);
        }
        let open_where = {
            let mut shown_3 = String::new();
            shown_3.push_str("s.ended_at IS NULL");
            shown_3 += &shown(
                world,
                &item(
                    world,
                    &where_,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([ended_guard.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_3)
        };
        let scope_4 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            let row = world
                .call(
                    &world
                        .call(
                            &world.get(&this, "_store").await?,
                            "holder",
                            Args::default(),
                        )
                        .await?,
                    "_read_one",
                    Args::new([
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str("SELECT COUNT(*) FROM sessions s WHERE ");
                            shown_6 += &shown(world, &open_where, ' ', "").await?;
                            Val::from(shown_6)
                        },
                        params.clone(),
                    ]),
                )
                .await?;
            return Ok(Flow::Return(if !row.is_none() {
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
        match leave(world, &scope_4, done_5).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_reclaim_estimate`
fn sqlite_session_maintenance_prune_reclaim_estimate(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let older_than_days = locals.take("older_than_days");
        let source = locals.take("source");
        let criteria = locals.take("criteria");
        let whole_lineages = locals.take("whole_lineages");
        let measure_total_bytes = locals.take("measure_total_bytes");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.housekeeping.maintenance:_prune_where",
                Args::new([
                    older_than_days.clone(),
                    source.clone(),
                    call(
                        world,
                        "persistence.sqlite.housekeeping.maintenance:asdict",
                        Args::new([criteria.clone()]),
                    )
                    .await?,
                ])
                .with("whole_lineages", whole_lineages.clone()),
            )
            .await?,
        )
        .await?;
        let where_ = part_1;
        let params = part_2;
        let [part_3, part_4] = unpack(world, &Val::tuple([Val::Int(0), Val::None])).await?;
        let mut prunable_bytes = part_3;
        let mut total_bytes = part_4;
        let mut prunable = Val::None;
        let mut total = Val::None;
        let scope_5 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
let holder = world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?;
let [part_9, part_10] = unpack(world, &call(world, "builtins:tuple", Args::new([{ let first_7 = world.call(&holder, "_read_one", Args::new([{ let mut shown_8 = String::new();
shown_8.push_str("SELECT (SELECT COUNT(*) FROM sessions s WHERE ");
shown_8 += &shown(world, &where_, ' ', "").await?;
shown_8.push_str("), (SELECT COUNT(*) FROM sessions)");
Val::from(shown_8) }, params.clone()])).await?;
if world.is_true(&first_7).await? { first_7 } else { Val::tuple([Val::Int(0), Val::Int(0)]) } }])).await?).await?;
prunable = part_9;
total = part_10;
if world.is_true(&prunable).await? {
let row_bytes = call(world, "persistence.sqlite.housekeeping.maintenance:_row_bytes_sql", Args::new([holder.clone()])).await?;
prunable_bytes = item(world, &{ let first_11 = world.call(&holder, "_read_one", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("SELECT COALESCE(SUM(");
shown_12 += &shown(world, &row_bytes, ' ', "").await?;
shown_12.push_str("), 0) FROM messages m WHERE m.session_id IN (SELECT s.id FROM sessions s WHERE ");
shown_12 += &shown(world, &where_, ' ', "").await?;
shown_12.push_str(")");
Val::from(shown_12) }, params.clone()])).await?;
if world.is_true(&first_11).await? { first_11 } else { Val::tuple([Val::Int(0)]) } }, &Val::Int(0)).await?;
if world.is_true(&measure_total_bytes).await? {
total_bytes = item(world, &{ let first_13 = world.call(&holder, "_read_one", Args::new([{ let mut shown_14 = String::new();
shown_14.push_str("SELECT COALESCE(SUM(");
shown_14 += &shown(world, &row_bytes, ' ', "").await?;
shown_14.push_str("), 0) FROM messages m");
Val::from(shown_14) }, list(vec![])])).await?;
if world.is_true(&first_13).await? { first_13 } else { Val::tuple([Val::Int(0)]) } }, &Val::Int(0)).await?;
}
}
Ok(Flow::Next)
}).await;
        leave(world, &scope_5, done_6).await?;
        call(
            world,
            "persistence.sqlite.housekeeping.maintenance:PruneReclaimEstimate",
            Args::default()
                .with(
                    "prunable",
                    call(world, "builtins:int", Args::new([prunable.clone()])).await?,
                )
                .with(
                    "total",
                    call(world, "builtins:int", Args::new([total.clone()])).await?,
                )
                .with(
                    "prunable_bytes",
                    call(world, "builtins:int", Args::new([prunable_bytes.clone()])).await?,
                )
                .with(
                    "total_bytes",
                    if total_bytes.is_none() {
                        Val::None
                    } else {
                        call(world, "builtins:int", Args::new([total_bytes.clone()])).await?
                    },
                ),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.list_idle_archive_candidates`
fn sqlite_session_maintenance_list_idle_archive_candidates(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let idle_days = locals.take("idle_days");
        let exclude_pinned = locals.take("exclude_pinned");
        if idle_days.is_none()
            || (ordered(world, &idle_days, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            return Ok(Val::tuple([]));
        }
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &op(
                world,
                Op::Mul,
                &call(world, "builtins:float", Args::new([idle_days.clone()])).await?,
                &Val::Float(86400.0),
            )
            .await?,
        )
        .await?;
        let pin_clause = if world.is_true(&exclude_pinned).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("AND ");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.housekeeping.maintenance:_not_pinned_sql",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        let mut rows = Val::None;
        let scope_2 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
rows = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_all", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("\n                SELECT s.id FROM sessions s\n                WHERE s.archived = 0\n                  AND COALESCE(s.end_reason, '') <> 'compression'\n                  ");
shown_4 += &shown(world, &pin_clause, ' ', "").await?;
shown_4.push_str("\n                  AND NOT (COALESCE(s.hidden, 0) <> 0 AND COALESCE(s.title, '') = ?)\n                  AND ");
shown_4 += &shown(world, &world.look_up("persistence.sqlite.housekeeping.maintenance:_LAST_ACTIVE_SQL").await?, ' ', "").await?;
shown_4.push_str(" < ?\n                ORDER BY s.started_at ASC\n                ");
Val::from(shown_4) }, Val::tuple([world.look_up("persistence.sqlite.housekeeping.maintenance:CANONICAL_BOT_CHAT_TITLE").await?, cutoff.clone()])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_2, done_3).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &rows).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let row = thing_7;
                    all_5.push(
                        call(
                            world,
                            "persistence.sqlite.housekeeping.maintenance:SessionId",
                            Args::new([item(world, &row, &Val::Int(0)).await?]),
                        )
                        .await?,
                    );
                }
                all_5
            })]),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.auto_archive_lineage`
fn sqlite_session_maintenance_auto_archive_lineage(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.shared("session_id");
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let holder = Shared::of(world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?);
return Ok(Flow::Return(call(world, "builtins:bool", Args::new([world.call(&holder.get(), "_execute_write", Args::new([world.closure("persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.auto_archive_lineage.<locals>.<lambda>", &[], sqlite_session_maintenance_auto_archive_lineage_lambda, vec![Param { name: "conn", kind: "", default: None }], &[("holder", &holder), ("session_id", &session_id)])])).await?])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.auto_archive_lineage.<locals>.<lambda>`
fn sqlite_session_maintenance_auto_archive_lineage_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let holder = locals.shared("holder");
        let session_id = locals.shared("session_id");
        Ok(call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_set_lineage_column_in_transaction",
            Args::new([
                holder.get(),
                conn.clone(),
                text("archived"),
                session_id.get(),
                Val::Int(1),
            ])
            .with(
                "extra_set_sql",
                text(", auto_archived = CASE WHEN archived = 0 THEN 1 ELSE auto_archived END"),
            ),
        )
        .await?)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.register_backend_heartbeat`
fn sqlite_session_maintenance_register_backend_heartbeat(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let backend_id = locals.take("backend_id");
        let pid = locals.take("pid");
        let started_at = locals.take("started_at");
        let last_heartbeat = locals.take("last_heartbeat");
        let profile = locals.take("profile");
        let host = locals.take("host");
        if !world.is_true(&backend_id).await? {
            return Ok(Val::None);
        }
        let ts = if last_heartbeat.is_none() {
            call(world, "time:time", Args::default()).await?
        } else {
            call(world, "builtins:float", Args::new([last_heartbeat.clone()])).await?
        };
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_write_sql", Args::new([text("INSERT INTO gateway_heartbeats (backend_id, pid, started_at, last_heartbeat, profile, host) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT(backend_id) DO UPDATE SET pid = excluded.pid, started_at = excluded.started_at, last_heartbeat = excluded.last_heartbeat, profile = excluded.profile, host = excluded.host"), Val::tuple([call(world, "builtins:str", Args::new([backend_id.clone()])).await?, call(world, "builtins:int", Args::new([pid.clone()])).await?, call(world, "builtins:float", Args::new([started_at.clone()])).await?, ts.clone(), call(world, "builtins:str", Args::new([profile.clone()])).await?, call(world, "builtins:str", Args::new([host.clone()])).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.clear_backend_heartbeat`
fn sqlite_session_maintenance_clear_backend_heartbeat(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let backend_id = locals.take("backend_id");
        if !world.is_true(&backend_id).await? {
            return Ok(Val::Bool(false));
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &world.get(&this, "_store").await?,
                                    "holder",
                                    Args::default(),
                                )
                                .await?,
                            "_write_rowcount",
                            Args::new([
                                text("DELETE FROM gateway_heartbeats WHERE backend_id = ?"),
                                Val::tuple([call(
                                    world,
                                    "builtins:str",
                                    Args::new([backend_id.clone()]),
                                )
                                .await?]),
                            ]),
                        )
                        .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            )));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.assert_export_safe`
fn sqlite_session_maintenance_assert_export_safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let max_messages = locals.take("max_messages");
        if ordered(
            world,
            &max_messages,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("max_messages must be non-negative")]),
                )
                .await?,
            )
            .await);
        }
        if equal(world, &max_messages, &Val::Int(0)).await? {
            return Ok(Val::Int(0));
        }
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
row = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_one", Args::new([text("SELECT COUNT(*) FROM (SELECT 1 FROM messages WHERE session_id = ? LIMIT ?)"), Val::tuple([session_id.clone(), op(world, Op::Add, &max_messages, &Val::Int(1)).await?])])).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        let message_count = call(
            world,
            "builtins:int",
            Args::new([if world.is_true(&row).await? {
                item(world, &row, &Val::Int(0)).await?
            } else {
                Val::Int(0)
            }]),
        )
        .await?;
        if ordered(
            world,
            &message_count,
            &max_messages,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.housekeeping.maintenance:ExportTooLarge",
                    Args::new([
                        session_id.clone(),
                        message_count.clone(),
                        max_messages.clone(),
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(message_count.clone())
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.session_projection_revision`
fn sqlite_session_maintenance_session_projection_revision(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let busy_timeout_s = locals.take("busy_timeout_s");
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_ctx_with_timeout", Args::new([busy_timeout_s.clone()])).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let own_snapshot = Val::Bool(!(world.is_true(&world.get(&conn, "in_transaction").await?).await?));
if world.is_true(&own_snapshot).await? {
world.call(&conn, "execute", Args::new([text("BEGIN")])).await?;
}
let done_6 = block(async {
if world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='state_meta'")])).await?, "fetchone", Args::default()).await?.is_none() {
return Ok(Flow::Return(Val::None));
}
let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT COALESCE((SELECT value FROM state_meta WHERE key=?), '0') WHERE (SELECT COUNT(*) FROM sqlite_schema WHERE type='trigger' AND tbl_name='sessions' AND name IN (?, ?, ?)) = ?"), Val::tuple({ let mut all_7 = Vec::new();
all_7.push(world.look_up("persistence.sqlite.housekeeping.maintenance:SESSIONS_LIST_REVISION_KEY").await?);
all_7.extend(world.items(&world.look_up("persistence.sqlite.housekeeping.maintenance:SESSIONS_LIST_REVISION_TRIGGERS").await?).await?);
all_7.push(call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.housekeeping.maintenance:SESSIONS_LIST_REVISION_TRIGGERS").await?])).await?);
all_7 })])).await?, "fetchone", Args::default()).await?;
if row.is_none() {
return Ok(Flow::Return(Val::None));
}
let cookie = item(world, &world.call(&world.call(&conn, "execute", Args::new([text("PRAGMA main.schema_version")])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?;
return Ok(Flow::Return(Val::tuple([call(world, "builtins:int", Args::new([item(world, &row, &Val::Int(0)).await?])).await?, call(world, "builtins:int", Args::new([cookie.clone()])).await?])));
}).await;
block(async {
if world.is_true(&own_snapshot).await? && world.is_true(&world.get(&conn, "in_transaction").await?).await? {
world.call(&conn, "rollback", Args::default()).await?;
}
Ok(Flow::Next)
}).await?;
match done_6? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.session_projection_digest`
fn sqlite_session_maintenance_session_projection_digest(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let busy_timeout_s = locals.take("busy_timeout_s");
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_ctx_with_timeout", Args::new([busy_timeout_s.clone()])).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let available = set(world, { let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &world.call(&conn, "execute", Args::new([text("PRAGMA table_info(sessions)")])).await?).await?;
while let Some(thing_8) = each_7.next(world).await? {
let row_2 = thing_8;
all_6.push(item(world, &row_2, &Val::Int(1)).await?);
}
all_6 }).await?;
let fields = call(world, "builtins:tuple", Args::new([list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &world.look_up("persistence.sqlite.housekeeping.maintenance:SESSION_PROJECTION_FIELDS").await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let field = thing_11;
if !(contains(world, &available, &field).await?) { continue; }
all_9.push(field.clone());
}
all_9 })])).await?;
if !world.is_true(&fields).await? {
return Ok(Flow::Return(Val::None));
}
let order = if contains(world, &available, &text("id")).await? { text(" ORDER BY id") } else { text("") };
let rows = world.call(&conn, "execute", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("SELECT ");
shown_12 += &shown(world, &world.call(&text(", "), "join", Args::new([fields.clone()])).await?, ' ', "").await?;
shown_12.push_str(" FROM sessions");
shown_12 += &shown(world, &order, ' ', "").await?;
Val::from(shown_12) }])).await?;
let digest = call(world, "hashlib:blake2b", Args::default().with("digest_size", Val::Int(16))).await?;
let mut each_13 = Each::of(world, &rows).await?;
while let Some(thing_14) = each_13.next(world).await? {
let row = thing_14;
world.call(&digest, "update", Args::new([world.call(&call(world, "builtins:repr", Args::new([call(world, "builtins:tuple", Args::new([row.clone()])).await?])).await?, "encode", Args::new([text("utf-8"), text("backslashreplace")])).await?])).await?;
world.call(&digest, "update", Args::new([Val::from(vec![0])])).await?;
}
return Ok(Flow::Return(Val::tuple([fields.clone(), world.call(&digest, "digest", Args::default()).await?])));
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.session_change_window`
fn sqlite_session_maintenance_session_change_window(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let max_rows = locals.take("max_rows");
        let named_ids = locals.take("named_ids");
        let since_revision = locals.take("since_revision");
        let max_outside = locals.take("max_outside");
        let busy_timeout_s = locals.take("busy_timeout_s");
        if (ordered(world, &max_rows, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
            || (ordered(world, &max_outside, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("max_rows and max_outside must be non-negative")]),
                )
                .await?,
            )
            .await);
        }
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_ctx_with_timeout", Args::new([busy_timeout_s.clone()])).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
let own_snapshot = Val::Bool(!(world.is_true(&world.get(&conn, "in_transaction").await?).await?));
if world.is_true(&own_snapshot).await? {
world.call(&conn, "execute", Args::new([text("BEGIN")])).await?;
}
let done_6 = block(async {
let available = set(world, { let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&conn, "execute", Args::new([text("PRAGMA table_info(sessions)")])).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row = thing_9;
all_7.push(item(world, &row, &Val::Int(1)).await?);
}
all_7 }).await?;
if !contains(world, &available, &text("id")).await? {
return Ok(Flow::Return(Val::None));
}
let fields = call(world, "builtins:tuple", Args::new([list({ let mut all_10 = Vec::new();
let mut each_11 = Each::of(world, &world.look_up("persistence.sqlite.housekeeping.maintenance:SESSION_PROJECTION_FIELDS").await?).await?;
while let Some(thing_12) = each_11.next(world).await? {
let col = thing_12;
if !(contains(world, &available, &col).await?) { continue; }
all_10.push(col.clone());
}
all_10 })])).await?;
return Ok(Flow::Return(call(world, "persistence.sqlite.housekeeping.maintenance:_change_window", Args::new([conn.clone(), fields.clone(), available.clone(), named_ids.clone(), since_revision.clone(), max_rows.clone(), max_outside.clone()])).await?));
}).await;
block(async {
if world.is_true(&own_snapshot).await? && world.is_true(&world.get(&conn, "in_transaction").await?).await? {
world.call(&conn, "rollback", Args::default()).await?;
}
Ok(Flow::Next)
}).await?;
match done_6? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.retained_tree_is_live`
fn sqlite_session_maintenance_retained_tree_is_live(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let worktree_path = locals.take("worktree_path");
        let pending_only = locals.take("pending_only");
        let inside = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_inside_tree",
            Args::new([worktree_path.clone()]),
        )
        .await?;
        let mut row = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_ctx_with_timeout", Args::new([world.look_up("persistence.sqlite.housekeeping.maintenance:_WORKTREE_READ_BUSY_S").await?])).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
world.call(&conn, "create_function", Args::new([text("hermes_inside_tree"), Val::Int(1), inside.clone()]).with("deterministic", Val::Bool(true))).await?;
let done_6 = block(async {
row = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &text("SELECT 1 FROM sessions s WHERE hermes_inside_tree(s.cwd) AND ("), &if world.is_true(&pending_only).await? { text("") } else { text("s.message_count>0 OR ") }).await?, &text("EXISTS (SELECT 1 FROM session_admissions a WHERE a.target_session_id=s.id AND a.status!='terminal')) LIMIT 1")).await?])).await?, "fetchone", Args::default()).await?;
Ok(Flow::Next)
}).await;
block(async {
world.call(&conn, "create_function", Args::new([text("hermes_inside_tree"), Val::Int(1), Val::None])).await?;
Ok(Flow::Next)
}).await?;
done_6?;
Ok(Flow::Next)
}).await;
leave(world, &scope_3, done_4).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::Bool(!row.is_none()))
    })
}

/// `persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.tree_served_sessions`
fn sqlite_session_maintenance_tree_served_sessions(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let worktree_path = locals.take("worktree_path");
        let mut chats = Val::None;
        let scope_1 = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let scope_3 = world.call(&world.call(&world.get(&this, "_store").await?, "holder", Args::default()).await?, "_read_ctx_with_timeout", Args::new([world.look_up("persistence.sqlite.housekeeping.maintenance:_WORKTREE_READ_BUSY_S").await?])).await?;
let entered_5 = enter(world, &scope_3).await?;
let done_4 = block(async {
let conn = entered_5;
world.call(&conn, "create_function", Args::new([text("hermes_inside_tree"), Val::Int(1), call(world, "persistence.sqlite.housekeeping.maintenance:_inside_tree", Args::new([worktree_path.clone()])).await?]).with("deterministic", Val::Bool(true))).await?;
let done_6 = block(async {
if world.is_true(&world.call(&world.call(&conn, "execute", Args::new([world.look_up("persistence.sqlite.housekeeping.maintenance:_SERVED_TREE_SQL").await?])).await?, "fetchone", Args::default()).await?).await? {
return Ok(Flow::Return(call(world, "persistence.sqlite.housekeeping.maintenance:TreeServeFacts", Args::default().with("served", Val::Bool(true))).await?));
}
chats = set(world, { let mut all_7 = Vec::new();
let mut each_8 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT chat_id FROM sessions WHERE hermes_inside_tree(cwd) AND chat_id IS NOT NULL")])).await?).await?;
while let Some(thing_9) = each_8.next(world).await? {
let row = thing_9;
all_7.push(item(world, &row, &Val::Int(0)).await?);
}
all_7 }).await?;
Ok(Flow::Next)
}).await;
block(async {
world.call(&conn, "create_function", Args::new([text("hermes_inside_tree"), Val::Int(1), Val::None])).await?;
Ok(Flow::Next)
}).await?;
match done_6? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_3, done_4).await? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "persistence.sqlite.housekeeping.maintenance:TreeServeFacts",
            Args::default().with("served", Val::Bool(false)).with(
                "chat_ids",
                call(world, "builtins:frozenset", Args::new([chats.clone()])).await?,
            ),
        )
        .await
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_journal_revision`
fn journal_revision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let names = Val::tuple({
            let mut all_1 = Vec::new();
            all_1.push(
                world
                    .look_up("persistence.sqlite.housekeeping.maintenance:SESSION_CHANGE_JOURNAL")
                    .await?,
            );
            all_1.extend(world.items(&world.look_up("persistence.sqlite.housekeeping.maintenance:SESSIONS_LIST_REVISION_TRIGGERS").await?).await?);
            all_1
        });
        let found = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                {
                                    let mut shown_2 = String::new();
                                    shown_2.push_str(
                                        "SELECT COUNT(*) FROM sqlite_schema WHERE name IN (",
                                    );
                                    shown_2 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &text(", "),
                                                "join",
                                                Args::new([op(
                                                    world,
                                                    Op::Mul,
                                                    &text("?"),
                                                    &call(
                                                        world,
                                                        "builtins:len",
                                                        Args::new([names.clone()]),
                                                    )
                                                    .await?,
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_2.push_str(")");
                                    Val::from(shown_2)
                                },
                                names.clone(),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        if !equal(
            world,
            &found,
            &call(world, "builtins:len", Args::new([names.clone()])).await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = ?"), Val::tuple([world.look_up("persistence.sqlite.housekeeping.maintenance:SESSIONS_LIST_REVISION_KEY").await?])])).await?, "fetchone", Args::default()).await?;
        Ok(if row.is_none() {
            Val::Int(0)
        } else {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        })
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_journaled_ids`
fn journaled_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let since = locals.take("since");
        let revision = locals.take("revision");
        if since.is_none()
            || revision.is_none()
            || (ordered(world, &revision, &since, std::cmp::Ordering::is_lt).await?)
        {
            return Ok(Val::None);
        }
        let rows = world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("SELECT session_id FROM ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.housekeeping.maintenance:SESSION_CHANGE_JOURNAL").await?, ' ', "").await?;
shown_1.push_str(" WHERE revision > ? AND revision <= ?");
Val::from(shown_1) }, Val::tuple([since.clone(), revision.clone()])])).await?, "fetchall", Args::default()).await?;
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &op(world, Op::Sub, &revision, &since).await?,
            )
            .await?
            {
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &rows).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let row = thing_4;
                            all_2.push(item(world, &row, &Val::Int(0)).await?);
                        }
                        all_2
                    })]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite.housekeeping.maintenance:_change_window`
fn change_window(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let fields = locals.take("fields");
        let available = locals.take("available");
        let named_ids = locals.take("named_ids");
        let since_revision = locals.take("since_revision");
        let max_rows = locals.take("max_rows");
        let max_outside = locals.take("max_outside");
        let columns = world
            .call(&text(", "), "join", Args::new([fields.clone()]))
            .await?;
        let revision = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_journal_revision",
            Args::new([conn.clone()]),
        )
        .await?;
        let tuples = world.call(&conn, "cursor", Args::default()).await?;
        world.set(&tuples, "row_factory", Val::None).await?;
        if world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT 1 FROM sessions LIMIT 1 OFFSET ?"),
                            Val::tuple([max_rows.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?
            .is_none()
        {
            return call(
                world,
                "persistence.sqlite.housekeeping.maintenance:SessionChangeWindow",
                Args::new([
                    call(
                        world,
                        "persistence.sqlite.housekeeping.maintenance:session_fingerprints",
                        Args::new([
                            world
                                .call(
                                    &tuples,
                                    "execute",
                                    Args::new([{
                                        let mut shown_1 = String::new();
                                        shown_1.push_str("SELECT ");
                                        shown_1 += &shown(world, &columns, ' ', "").await?;
                                        shown_1.push_str(" FROM sessions");
                                        Val::from(shown_1)
                                    }]),
                                )
                                .await?,
                            fields.clone(),
                        ]),
                    )
                    .await?,
                    NewDict::default().done(),
                    Val::Bool(false),
                    revision.clone(),
                ]),
            )
            .await;
        }
        if !(ordered(
            world,
            &set(world, vec![text("last_activity_at"), text("started_at")]).await?,
            &available,
            std::cmp::Ordering::is_le,
        )
        .await?)
        {
            return Ok(Val::None);
        }
        let rows = call(world, "persistence.sqlite.housekeeping.maintenance:session_fingerprints", Args::new([world.call(&tuples, "execute", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("SELECT ");
shown_2 += &shown(world, &columns, ' ', "").await?;
shown_2.push_str(" FROM sessions ORDER BY COALESCE(last_activity_at, started_at) DESC, started_at DESC LIMIT ?");
Val::from(shown_2) }, Val::tuple([max_rows.clone()])])).await?, fields.clone()])).await?;
        let touched = call(
            world,
            "persistence.sqlite.housekeeping.maintenance:_journaled_ids",
            Args::new([conn.clone(), since_revision.clone(), revision.clone()]),
        )
        .await?;
        let missing = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_6 = Vec::new();
                        all_6.extend(world.items(&named_ids).await?);
                        all_6.extend(
                            world
                                .items(&{
                                    let first_7 = touched.clone();
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        Val::tuple([])
                                    }
                                })
                                .await?,
                        );
                        all_6
                    }),
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let sid = thing_5;
                    if !(!contains(world, &rows, &sid).await?) {
                        continue;
                    }
                    all_3.push(sid.clone());
                }
                all_3
            })
            .await?]),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([missing.clone()])).await?,
            &max_outside,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return call(
                world,
                "persistence.sqlite.housekeeping.maintenance:SessionChangeWindow",
                Args::new([
                    rows.clone(),
                    Val::None,
                    Val::Bool(true),
                    revision.clone(),
                    touched.clone(),
                ]),
            )
            .await;
        }
        let outside = NewDict::default().done();
        let mut each_8 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([missing.clone()])).await?,
                    world
                        .look_up(
                            "persistence.sqlite.housekeeping.maintenance:_OUTSIDE_IDS_PER_QUERY",
                        )
                        .await?,
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let start = thing_9;
            let chunk = item(world, &missing, &slice(world, start.clone(), op(world, Op::Add, &start, &world.look_up("persistence.sqlite.housekeeping.maintenance:_OUTSIDE_IDS_PER_QUERY").await?).await?, Val::None).await?).await?;
            world
                .call(
                    &outside,
                    "update",
                    Args::new([call(
                        world,
                        "persistence.sqlite.housekeeping.maintenance:session_fingerprints",
                        Args::new([
                            world
                                .call(
                                    &tuples,
                                    "execute",
                                    Args::new([
                                        {
                                            let mut shown_10 = String::new();
                                            shown_10.push_str("SELECT ");
                                            shown_10 += &shown(world, &columns, ' ', "").await?;
                                            shown_10.push_str(" FROM sessions WHERE id IN (");
                                            shown_10 += &shown(
                                                world,
                                                &world
                                                    .call(
                                                        &text(", "),
                                                        "join",
                                                        Args::new([op(
                                                            world,
                                                            Op::Mul,
                                                            &text("?"),
                                                            &call(
                                                                world,
                                                                "builtins:len",
                                                                Args::new([chunk.clone()]),
                                                            )
                                                            .await?,
                                                        )
                                                        .await?]),
                                                    )
                                                    .await?,
                                                ' ',
                                                "",
                                            )
                                            .await?;
                                            shown_10.push_str(")");
                                            Val::from(shown_10)
                                        },
                                        chunk.clone(),
                                    ]),
                                )
                                .await?,
                            fields.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        call(
            world,
            "persistence.sqlite.housekeeping.maintenance:SessionChangeWindow",
            Args::new([
                rows.clone(),
                outside.clone(),
                Val::Bool(true),
                revision.clone(),
                touched.clone(),
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.housekeeping.maintenance:_group_lineage_batches",
        group_lineage_batches
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_group_lineage_batches.<locals>.find",
        group_lineage_batches_find
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_group_lineage_batches.<locals>.union",
        group_lineage_batches_union
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_continuation_parents",
        continuation_parents
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_drop_parents_with_surviving_continuations",
        drop_parents_with_surviving_continuations
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_select_matching_ids",
        select_matching_ids
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_prune_progress",
        prune_progress
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_id_chunks",
        id_chunks
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_placeholders",
        placeholders
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_escape_like",
        escape_like
    ),
    code!("persistence.sqlite.housekeeping.maintenance:_like", like),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_cwd_prefix_filter",
        cwd_prefix_filter
    ),
    code!("persistence.sqlite.housekeeping.maintenance:_one", one),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_one.<locals>.<lambda>",
        one_lambda
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:<lambda>:225",
        lambda
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_continued_ancestors_sql",
        continued_ancestors_sql
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_prune_filter_where",
        prune_filter_where
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_prune_where",
        prune_where
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_row_bytes_sql",
        row_bytes_sql
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_inside_tree",
        inside_tree
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_inside_tree.<locals>.key",
        inside_tree_key
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_inside_tree.<locals>.inside",
        inside_tree_inside
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.__init__",
        sqlite_session_maintenance_init
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_sessions",
        sqlite_session_maintenance_prune_sessions
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_sessions.<locals>._do_batch",
        sqlite_session_maintenance_prune_sessions_do_batch
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_sessions.<locals>._do_cleanup",
        sqlite_session_maintenance_prune_sessions_do_cleanup
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_empty_ghost_sessions",
        sqlite_session_maintenance_prune_empty_ghost_sessions
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_empty_ghost_sessions.<locals>._do_batch",
        sqlite_session_maintenance_prune_empty_ghost_sessions_do_batch
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_stale_open_empty_sessions",
        sqlite_session_maintenance_prune_stale_open_empty_sessions
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_stale_open_empty_sessions.<locals>._do_batch",
        sqlite_session_maintenance_prune_stale_open_empty_sessions_do_batch
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.sweep_orphaned_sessions",
        sqlite_session_maintenance_sweep_orphaned_sessions
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.sweep_orphaned_sessions.<locals>._do",
        sqlite_session_maintenance_sweep_orphaned_sessions_do
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.compact_settled_results",
        sqlite_session_maintenance_compact_settled_results
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.list_prune_candidates",
        sqlite_session_maintenance_list_prune_candidates
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.count_prune_matches",
        sqlite_session_maintenance_count_prune_matches
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.count_open_prune_matches",
        sqlite_session_maintenance_count_open_prune_matches
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.prune_reclaim_estimate",
        sqlite_session_maintenance_prune_reclaim_estimate
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.list_idle_archive_candidates",
        sqlite_session_maintenance_list_idle_archive_candidates
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.auto_archive_lineage",
        sqlite_session_maintenance_auto_archive_lineage
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.auto_archive_lineage.<locals>.<lambda>",
        sqlite_session_maintenance_auto_archive_lineage_lambda
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.register_backend_heartbeat",
        sqlite_session_maintenance_register_backend_heartbeat
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.clear_backend_heartbeat",
        sqlite_session_maintenance_clear_backend_heartbeat
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.assert_export_safe",
        sqlite_session_maintenance_assert_export_safe
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.session_projection_revision",
        sqlite_session_maintenance_session_projection_revision
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.session_projection_digest",
        sqlite_session_maintenance_session_projection_digest
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.session_change_window",
        sqlite_session_maintenance_session_change_window
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.retained_tree_is_live",
        sqlite_session_maintenance_retained_tree_is_live
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:SQLiteSessionMaintenance.tree_served_sessions",
        sqlite_session_maintenance_tree_served_sessions
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_journal_revision",
        journal_revision
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_journaled_ids",
        journaled_ids
    ),
    code!(
        "persistence.sqlite.housekeeping.maintenance:_change_window",
        change_window
    ),
];
