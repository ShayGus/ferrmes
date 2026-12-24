//! `persistence.sqlite.workers._receipt` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.workers._receipt:_page_key`
fn page_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let sequence = locals.take("sequence");
        let page = locals.take("page");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.workers._receipt:ANNOTATION_PAGE_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(world, &execution_id, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &sequence, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &page, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite.workers._receipt:drop_annotation_pages`
fn drop_annotation_pages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let prefix = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite.workers._receipt:ANNOTATION_PAGE_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(world, &execution_id, ' ', "").await?;
            shown_1.push_str(":");
            Val::from(shown_1)
        };
        world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("DELETE FROM state_meta WHERE key >= ? AND key < ?"),
                    Val::tuple([
                        prefix.clone(),
                        op(world, Op::Add, &prefix, &text("\u{10ffff}")).await?,
                    ]),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.workers._receipt:_split_pages`
fn split_pages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let annotations = locals.take("annotations");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([list(vec![]), list(vec![]), Val::Int(2)]),
        )
        .await?;
        let pages = part_1;
        let mut page = part_2;
        let mut size = part_3;
        let mut each_4 = Each::of(world, &annotations).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let item_ = thing_5;
            let text_ = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(
                        world,
                        "json:dumps",
                        Args::new([item_.clone()])
                            .with("ensure_ascii", Val::Bool(true))
                            .with("allow_nan", Val::Bool(false))
                            .with("separators", Val::tuple([text(","), text(":")])),
                    )
                    .await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            if world.is_true(&page).await?
                && (ordered(
                    world,
                    &op(world, Op::Add, &size, &text_).await?,
                    &world
                        .look_up(
                            "persistence.sqlite.workers._receipt:RECEIPT_ANNOTATION_PAGE_BYTES",
                        )
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world
                    .call(&pages, "append", Args::new([page.clone()]))
                    .await?;
                let [part_6, part_7] =
                    unpack(world, &Val::tuple([list(vec![]), Val::Int(2)])).await?;
                page = part_6;
                size = part_7;
            }
            world
                .call(&page, "append", Args::new([item_.clone()]))
                .await?;
            size = change(world, Op::Add, &size, &text_).await?;
        }
        world
            .call(&pages, "append", Args::new([page.clone()]))
            .await?;
        Ok(pages.clone())
    })
}

/// `persistence.sqlite.workers._receipt:wire_result`
fn wire_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let operation = locals.take("operation");
        let annotations = if world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&result, "get", Args::new([text("annotations")]))
                .await?
        } else {
            Val::None
        };
        if (equal(world, &operation, &text("receipt.annotations")).await?)
            || !(world
                .is_instance(&annotations, &world.name("builtins:list")?)
                .await?)
        {
            return Ok(result.clone());
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([call(
                    world,
                    "json:dumps",
                    Args::new([annotations.clone()])
                        .with("ensure_ascii", Val::Bool(true))
                        .with("allow_nan", Val::Bool(false))
                        .with("separators", Val::tuple([text(","), text(":")])),
                )
                .await?]),
            )
            .await?,
            &world
                .look_up("persistence.sqlite.workers._receipt:RECEIPT_ANNOTATION_PAGE_BYTES")
                .await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(result.clone());
        }
        let compact = {
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&result, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!equal(world, &key, &text("annotations")).await?) {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        Ok({
            let new_6 = NewDict::default();
            new_6.all(&compact, world).await?;
            new_6.put(
                text("annotation_pages"),
                call(
                    world,
                    "builtins:len",
                    Args::new([call(
                        world,
                        "persistence.sqlite.workers._receipt:_split_pages",
                        Args::new([annotations.clone()]),
                    )
                    .await?]),
                )
                .await?,
            );
            new_6.put(
                text("annotation_count"),
                call(world, "builtins:len", Args::new([annotations.clone()])).await?,
            );
            new_6.done()
        })
    })
}

/// `persistence.sqlite.workers._receipt:annotation_page`
fn annotation_page(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let execution_id = locals.take("execution_id");
        let payload = locals.take("payload");
        let cache = locals.take("cache");
        if (!equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("sequence"), text("page")]).await?,
        )
        .await?)
            || (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &payload, &text("sequence")).await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            ))
            || (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &payload, &text("page")).await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            ))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(world, &payload, &text("sequence")).await?,
                item(world, &payload, &text("page")).await?,
            ]),
        )
        .await?;
        let sequence = part_1;
        let page = part_2;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT value FROM state_meta WHERE key=?"),
                            Val::tuple([call(
                                world,
                                "persistence.sqlite.workers._receipt:_page_key",
                                Args::new([execution_id.clone(), sequence.clone(), page.clone()]),
                            )
                            .await?]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !row.is_none() {
            return Ok({
                let new_3 = NewDict::default();
                new_3.put(
                    text("annotations"),
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &row, &Val::Int(0)).await?]),
                    )
                    .await?,
                );
                new_3.done()
            });
        }
        let stored = world.call(&world.call(&conn, "execute", Args::new([text("SELECT result_json FROM worker_receipts WHERE execution_id=? AND sequence=?"), Val::tuple([execution_id.clone(), sequence.clone()])])).await?, "fetchone", Args::default()).await?;
        let result = if !stored.is_none()
            && world
                .is_true(&item(world, &stored, &Val::Int(0)).await?)
                .await?
        {
            call(
                world,
                "json:loads",
                Args::new([item(world, &stored, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::None
        };
        let annotations = if world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&result, "get", Args::new([text("annotations")]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&annotations, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("not_found")]).with("field", text("page")),
                )
                .await?,
            )
            .await);
        }
        let pages = call(
            world,
            "persistence.sqlite.workers._receipt:_split_pages",
            Args::new([annotations.clone()]),
        )
        .await?;
        if !('compare: {
            let side_6 = Val::Int(0);
            let side_4 = page.clone();
            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_5 = call(world, "builtins:len", Args::new([pages.clone()])).await?;
            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_lt).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("not_found")]).with("field", text("page")),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&cache).await? {
            world
                .call(
                    &conn,
                    "executemany",
                    Args::new([
                        text("INSERT OR REPLACE INTO state_meta(key, value) VALUES (?, ?)"),
                        list({
                            let mut all_7 = Vec::new();
                            let mut each_8 = Each::of(
                                world,
                                &call(world, "builtins:enumerate", Args::new([pages.clone()]))
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_9) = each_8.next(world).await? {
                                let [part_10, part_11] = unpack(world, &thing_9).await?;
                                let i = part_10;
                                let items = part_11;
                                all_7.push(Val::tuple([
                                    call(
                                        world,
                                        "persistence.sqlite.workers._receipt:_page_key",
                                        Args::new([
                                            execution_id.clone(),
                                            sequence.clone(),
                                            i.clone(),
                                        ]),
                                    )
                                    .await?,
                                    call(
                                        world,
                                        "json:dumps",
                                        Args::new([items.clone()])
                                            .with("ensure_ascii", Val::Bool(true))
                                            .with("allow_nan", Val::Bool(false)),
                                    )
                                    .await?,
                                ]));
                            }
                            all_7
                        }),
                    ]),
                )
                .await?;
        }
        Ok({
            let new_12 = NewDict::default();
            new_12.put(text("annotations"), item(world, &pages, &page).await?);
            new_12.done()
        })
    })
}

/// `persistence.sqlite.workers._receipt:_worker_append`
fn worker_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                    &set(world, vec![text("messages"), text("turn_lease_holder")]).await?,
                )
                .await?,
            )
            .await?
            || (!contains(world, &payload, &text("messages")).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let messages = item(world, &payload, &text("messages")).await?;
        if !(world
            .is_instance(&messages, &world.name("builtins:list")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let mut each_1 = Each::of(world, &messages).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let msg = thing_2;
            if !(world
                .is_instance(&msg, &world.name("builtins:dict")?)
                .await?)
                || world
                    .is_true(
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:set", Args::new([msg.clone()])).await?,
                            &world
                                .look_up("persistence.sqlite.workers._receipt:_MESSAGE_FIELDS")
                                .await?,
                        )
                        .await?,
                    )
                    .await?
                || (!contains(
                    world,
                    &Val::tuple([
                        text("user"),
                        text("assistant"),
                        text("system"),
                        text("tool"),
                    ]),
                    &world.call(&msg, "get", Args::new([text("role")])).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._receipt:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            if (contains(world, &msg, &text("_row_id")).await?) && !(world.is_true(&world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM messages WHERE id=? AND session_id=?"), Val::tuple([item(world, &msg, &text("_row_id")).await?, session_id.clone()])])).await?, "fetchone", Args::default()).await?).await?) {
return Err(raised(world, &call(world, "persistence.sqlite.workers._receipt:AuthorityRefusal", Args::new([text("permission_denied")])).await?).await);
}
        }
        let lease_holder = world
            .call(&payload, "get", Args::new([text("turn_lease_holder")]))
            .await?;
        if !lease_holder.is_none() {
            call(
                world,
                "persistence.sqlite.workers._receipt:_text",
                Args::new([lease_holder.clone()]),
            )
            .await?;
        }
        let append_messages_in_transaction = world
            .look_up(
                "persistence.sqlite.conversation._store.messages:_append_messages_in_transaction",
            )
            .await?;
        let count = world
            .call(
                &append_messages_in_transaction,
                "__call__",
                Args::new([
                    holder.clone(),
                    conn.clone(),
                    session_id.clone(),
                    messages.clone(),
                ])
                .with("turn_lease_holder", lease_holder.clone()),
            )
            .await?;
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("count"), count.clone());
            new_3.put(
                text("annotations"),
                call(
                    world,
                    "persistence.sqlite.workers._receipt:row_annotations",
                    Args::new([messages.clone()]),
                )
                .await?,
            );
            new_3.done()
        })
    })
}

/// `persistence.sqlite.workers._receipt:_worker_turn`
fn worker_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let operation = locals.take("operation");
        let time = world.look_up("time").await?;
        let claim_lease_row = world
            .look_up("persistence.sqlite.authority.coordination:_claim_lease_row")
            .await?;
        let session_turn_lease_key_on_conn = world.look_up("persistence.sqlite.conversation._store.compression:_session_turn_lease_key_on_conn").await?;
        let holder_process_is_dead = Shared::of(
            world
                .look_up("process_identity:holder_process_is_dead")
                .await?,
        );
        if !equal(
            world,
            &call(world, "builtins:set", Args::new([payload.clone()])).await?,
            &set(world, vec![text("holder"), text("ttl_seconds")]).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let lease_holder = call(
            world,
            "persistence.sqlite.workers._receipt:_text",
            Args::new([item(world, &payload, &text("holder")).await?]),
        )
        .await?;
        let ttl = world
            .call(
                &payload,
                "get",
                Args::new([text("ttl_seconds"), Val::Int(300)]),
            )
            .await?;
        if (!contains(
            world,
            &Val::tuple([world.name("builtins:float")?, world.name("builtins:int")?]),
            &call(world, "builtins:type", Args::new([ttl.clone()])).await?,
        )
        .await?)
            || !('compare: {
                let side_3 = Val::Float(0.1);
                let side_1 = ttl.clone();
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = Val::Int(3600);
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let key = world
            .call(
                &session_turn_lease_key_on_conn,
                "__call__",
                Args::new([holder.clone(), conn.clone(), session_id.clone()]),
            )
            .await?;
        let now = Shared::of(world.call(&time, "time", Args::default()).await?);
        let mut value = Val::None;
        if equal(world, &operation, &text("turn.acquire")).await? {
            value = item(world, &world.call(&claim_lease_row, "__call__", Args::new([conn.clone(), text("session_turn_leases"), text("conversation_id"), key.clone(), lease_holder.clone(), now.get(), op(world, Op::Add, &now.get(), &ttl).await?, world.closure("persistence.sqlite.workers._receipt:_worker_turn.<locals>.<lambda>", &[], worker_turn_lambda, vec![Param { name: "h", kind: "", default: None }, Param { name: "e", kind: "", default: None }], &[("holder_process_is_dead", &holder_process_is_dead), ("now", &now)])])).await?, &Val::Int(0)).await?;
        } else {
            value = Val::Bool(ordered(world, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE session_turn_leases SET expires_at=? WHERE conversation_id=? AND holder=?"), Val::tuple([op(world, Op::Add, &now.get(), &ttl).await?, key.clone(), lease_holder.clone()])])).await?, "rowcount").await?, &Val::Int(0), std::cmp::Ordering::is_gt).await?);
        }
        Ok({
            let new_4 = NewDict::default();
            new_4.put(text("value"), value.clone());
            new_4.done()
        })
    })
}

/// `persistence.sqlite.workers._receipt:_worker_turn.<locals>.<lambda>`
fn worker_turn_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let h = locals.take("h");
        let e = locals.take("e");
        let holder_process_is_dead = locals.shared("holder_process_is_dead");
        let now = locals.shared("now");
        Ok({
            let first_1 = Val::Bool(
                ordered(
                    world,
                    &call(world, "builtins:float", Args::new([e.clone()])).await?,
                    &now.get(),
                    std::cmp::Ordering::is_le,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &holder_process_is_dead.get(),
                        "__call__",
                        Args::new([h.clone()]),
                    )
                    .await?
            }
        })
    })
}

/// `persistence.sqlite.workers._receipt:_worker_usage`
fn worker_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let mut payload = locals.take("payload");
        let auxiliary = locals.take("auxiliary");
        let model_usage_fields = world
            .look_up("persistence.sqlite.conversation._store.usage:_MODEL_USAGE_FIELDS")
            .await?;
        let token_counters = world
            .look_up("persistence.sqlite.conversation._store.usage:_TOKEN_COUNTERS")
            .await?;
        let record_model_usage = world
            .look_up("persistence.sqlite.conversation._store.usage:_record_model_usage")
            .await?;
        let update_token_counts_in_transaction = world
            .look_up(
                "persistence.sqlite.conversation._store.usage:_update_token_counts_in_transaction",
            )
            .await?;
        let mut source = Val::None;
        if !world.is_true(&auxiliary).await? {
            let raw = world
                .call(&payload, "get", Args::new([text("source")]))
                .await?;
            source = if world
                .is_instance(&raw, &world.name("builtins:str")?)
                .await?
            {
                raw.clone()
            } else {
                Val::None
            };
            payload = {
                let new_1 = NewDict::default();
                let mut each_2 = Each::of(
                    world,
                    &world.call(&payload, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let v = part_5;
                    if !(!equal(world, &k, &text("source")).await?) {
                        continue;
                    }
                    new_1.put(k.clone(), v.clone());
                }
                new_1.done()
            };
        }
        let allowed = if world.is_true(&auxiliary).await? {
            op(
                world,
                Op::Or,
                &op(
                    world,
                    Op::Sub,
                    &model_usage_fields,
                    &set(
                        world,
                        vec![
                            text("billing_mode"),
                            text("actual_cost_usd"),
                            text("cost_status"),
                            text("cost_source"),
                        ],
                    )
                    .await?,
                )
                .await?,
                &set(world, vec![text("task")]).await?,
            )
            .await?
        } else {
            op(
                world,
                Op::Or,
                &model_usage_fields,
                &set(
                    world,
                    vec![
                        text("pricing_version"),
                        text("absolute"),
                        text("task"),
                        text("prompt_cache_clock"),
                    ],
                )
                .await?,
            )
            .await?
        };
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                    &allowed,
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let mut valid = Val::None;
        let mut each_6 = Each::of(
            world,
            &world.call(&payload, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let key = part_8;
            let value = part_9;
            if contains(
                world,
                &Val::tuple({
                    let mut all_13 = Vec::new();
                    all_13.extend(world.items(&token_counters).await?);
                    all_13.push(text("api_call_count"));
                    all_13
                }),
                &key,
            )
            .await?
            {
                valid = Val::Bool(
                    (is_same(
                        &call(world, "builtins:type", Args::new([value.clone()])).await?,
                        &world.name("builtins:int")?,
                    )) && ('compare: {
                        let side_12 = Val::Int(0);
                        let side_10 = value.clone();
                        if !(ordered(world, &side_12, &side_10, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_11 = op(world, Op::Pow, &Val::Int(2), &Val::Int(53)).await?;
                        if !(ordered(world, &side_10, &side_11, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    }),
                );
            } else if contains(
                world,
                &Val::tuple([text("estimated_cost_usd"), text("actual_cost_usd")]),
                &key,
            )
            .await?
            {
                valid = {
                    let first_17 = Val::Bool(value.is_none());
                    if world.is_true(&first_17).await? {
                        first_17
                    } else {
                        Val::Bool(
                            (contains(
                                world,
                                &Val::tuple([
                                    world.name("builtins:int")?,
                                    world.name("builtins:float")?,
                                ]),
                                &call(world, "builtins:type", Args::new([value.clone()])).await?,
                            )
                            .await?)
                                && ('compare: {
                                    let side_16 = Val::Int(0);
                                    let side_14 = value.clone();
                                    if !(ordered(
                                        world,
                                        &side_16,
                                        &side_14,
                                        std::cmp::Ordering::is_le,
                                    )
                                    .await?)
                                    {
                                        break 'compare false;
                                    }
                                    let side_15 = Val::Float(1000000000000.0);
                                    if !(ordered(
                                        world,
                                        &side_14,
                                        &side_15,
                                        std::cmp::Ordering::is_le,
                                    )
                                    .await?)
                                    {
                                        break 'compare false;
                                    }
                                    true
                                }),
                        )
                    }
                };
            } else if equal(world, &key, &text("absolute")).await? {
                valid = Val::Bool(is_same(
                    &call(world, "builtins:type", Args::new([value.clone()])).await?,
                    &world.name("builtins:bool")?,
                ));
            } else {
                valid = {
                    let first_19 = Val::Bool(value.is_none());
                    if world.is_true(&first_19).await? {
                        first_19
                    } else {
                        {
                            let first_18 = Val::Bool(
                                world
                                    .is_instance(&value, &world.name("builtins:str")?)
                                    .await?,
                            );
                            if world.is_true(&first_18).await? {
                                Val::Bool(
                                    ordered(
                                        world,
                                        &call(world, "builtins:len", Args::new([value.clone()]))
                                            .await?,
                                        &Val::Int(4096),
                                        std::cmp::Ordering::is_le,
                                    )
                                    .await?,
                                )
                            } else {
                                first_18
                            }
                        }
                    }
                };
            }
            if !world.is_true(&valid).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._receipt:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if world.is_true(&auxiliary).await? {
            if !(world
                .is_true(
                    &world
                        .call(&payload, "get", Args::new([text("task")]))
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._receipt:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            let usage_kwargs = {
                let new_20 = NewDict::default();
                new_20.put(text("api_call_count"), Val::Int(1));
                new_20.all(&payload, world).await?;
                new_20.done()
            };
            world
                .call(
                    &record_model_usage,
                    "__call__",
                    Args::new([holder.clone(), conn.clone(), session_id.clone()])
                        .all_named(&usage_kwargs, world)
                        .await?,
                )
                .await?;
        } else {
            if !world
                .call(&payload, "get", Args::new([text("prompt_cache_clock")]))
                .await?
                .is_none()
            {
                let stamp_cache_generation = world
                    .look_up("persistence.sqlite.workers._context:stamp_cache_generation")
                    .await?;
                payload = call(
                    world,
                    "builtins:dict",
                    Args::new([payload.clone()]).with(
                        "prompt_cache_clock",
                        world
                            .call(
                                &stamp_cache_generation,
                                "__call__",
                                Args::new([
                                    conn.clone(),
                                    session_id.clone(),
                                    item(world, &payload, &text("prompt_cache_clock")).await?,
                                ]),
                            )
                            .await?,
                    ),
                )
                .await?;
            }
            world
                .call(
                    &update_token_counts_in_transaction,
                    "__call__",
                    Args::new([holder.clone(), conn.clone(), session_id.clone()])
                        .all_named(&payload, world)
                        .await?,
                )
                .await?;
            let created_surface = world
                .look_up("session_rules.surfaces:created_surface")
                .await?;
            let unset_created_sql = world
                .look_up("persistence.sqlite.conversation._store.compression:_UNSET_CREATED_SQL")
                .await?;
            let stamp_compression_ancestors = world.look_up("persistence.sqlite.conversation._store.compression:stamp_compression_ancestors").await?;
            let surfaced = world
                .call(&created_surface, "__call__", Args::new([source.clone()]))
                .await?;
            if world.is_true(&surfaced).await? {
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            op(
                                world,
                                Op::Add,
                                &text("UPDATE sessions SET created_source=? WHERE id=? AND "),
                                &world
                                    .call(
                                        &unset_created_sql,
                                        "format",
                                        Args::default().with("col", text("created_source")),
                                    )
                                    .await?,
                            )
                            .await?,
                            Val::tuple([surfaced.clone(), session_id.clone()]),
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &stamp_compression_ancestors,
                        "__call__",
                        Args::new([conn.clone(), session_id.clone()]),
                    )
                    .await?;
            }
        }
        Ok({
            let new_21 = NewDict::default();
            new_21.put(text("value"), Val::None);
            new_21.done()
        })
    })
}

/// `persistence.sqlite.workers._receipt:_worker_finish`
fn worker_finish(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        if world.is_true(&payload).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("status"), text("terminal"));
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._receipt:_worker_tool_dispatch`
fn worker_tool_dispatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let time = world.look_up("time").await?;
        if !(world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                &set(world, vec![text("tool_call_id"), text("tool_name")]).await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("tool_dispatch"), {
                let new_2 = NewDict::default();
                new_2.put(text("session_id"), session_id.clone());
                new_2.put(
                    text("tool_call_id"),
                    call(
                        world,
                        "persistence.sqlite.workers._receipt:_text",
                        Args::new([item(world, &payload, &text("tool_call_id")).await?]),
                    )
                    .await?,
                );
                new_2.put(
                    text("tool_name"),
                    call(
                        world,
                        "persistence.sqlite.workers._receipt:_text",
                        Args::new([item(world, &payload, &text("tool_name")).await?]),
                    )
                    .await?,
                );
                new_2.put(
                    text("dispatched_at"),
                    world.call(&time, "time", Args::default()).await?,
                );
                new_2.done()
            });
            new_1.done()
        })
    })
}

/// `persistence.sqlite.workers._receipt:worker_tool_dispatches`
fn worker_tool_dispatches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let mut rows = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT r.execution_id, r.sequence, r.result_json, w.generation FROM worker_executions w JOIN worker_receipts r ON r.execution_id=w.execution_id WHERE w.session_id=? AND json_valid(r.result_json) AND json_type(r.result_json, '$.tool_dispatch')='object' ORDER BY r.execution_id, r.sequence"), Val::tuple([session_id.clone()])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &rows).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let row = thing_6;
                all_4.push(
                    call(
                        world,
                        "builtins:dict",
                        Args::new([item(
                            world,
                            &call(
                                world,
                                "json:loads",
                                Args::new([item(world, &row, &Val::Int(2)).await?]),
                            )
                            .await?,
                            &text("tool_dispatch"),
                        )
                        .await?])
                        .with("execution_id", item(world, &row, &Val::Int(0)).await?)
                        .with("sequence", item(world, &row, &Val::Int(1)).await?)
                        .with("generation", item(world, &row, &Val::Int(3)).await?),
                    )
                    .await?,
                );
            }
            all_4
        }))
    })
}

/// `persistence.sqlite.workers._receipt:mutate_worker_execution`
fn mutate_worker_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let epoch = locals.take("epoch");
        let execution_id = locals.shared("execution_id");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let sequence = locals.take("sequence");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let worker_prompt = world
            .look_up("persistence.sqlite.workers._context:worker_prompt")
            .await?;
        let worker_row_role = world
            .look_up("persistence.sqlite.workers._context:worker_row_role")
            .await?;
        let worker_sidecars = world
            .look_up("persistence.sqlite.workers._context:worker_sidecars")
            .await?;
        let worker_tail_role = world
            .look_up("persistence.sqlite.workers._context:worker_tail_role")
            .await?;
        let worker_tool_names = world
            .look_up("persistence.sqlite.workers._context:worker_tool_names")
            .await?;
        let worker_compression_handlers = world
            .look_up("persistence.sqlite.workers._compression:WORKER_COMPRESSION_HANDLERS")
            .await?;
        let worker_lifecycle_handlers = world
            .look_up("persistence.sqlite.workers._lifecycle:WORKER_LIFECYCLE_HANDLERS")
            .await?;
        let handlers = {
            let new_1 = NewDict::default();
            new_1.all(&worker_lifecycle_handlers, world).await?;
            new_1.all(&worker_compression_handlers, world).await?;
            new_1.put(text("session.prompt"), worker_prompt.clone());
            new_1.put(text("session.sidecars"), worker_sidecars.clone());
            new_1.put(text("session.tools"), worker_tool_names.clone());
            new_1.put(text("session.tail_role"), worker_tail_role.clone());
            new_1.put(text("session.row_role"), worker_row_role.clone());
            new_1.put(
                text("transcript.append"),
                world
                    .look_up("persistence.sqlite.workers._receipt:_worker_append")
                    .await?,
            );
            new_1.put(
                text("receipt.annotations"),
                world.closure(
                    "persistence.sqlite.workers._receipt:mutate_worker_execution.<locals>.<lambda>",
                    &[],
                    mutate_worker_execution_lambda,
                    vec![
                        Param {
                            name: "holder",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "conn",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "sid",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "p",
                            kind: "",
                            default: None,
                        },
                    ],
                    &[("execution_id", &execution_id)],
                ),
            );
            new_1.put(
                text("execution.finish"),
                world
                    .look_up("persistence.sqlite.workers._receipt:_worker_finish")
                    .await?,
            );
            new_1.put(
                text("tool.dispatch"),
                world
                    .look_up("persistence.sqlite.workers._receipt:_worker_tool_dispatch")
                    .await?,
            );
            new_1.put(
                text("usage.main"),
                world
                    .look_up("persistence.sqlite.workers._receipt:_worker_usage")
                    .await?,
            );
            new_1.put(
                text("usage.auxiliary"),
                world.closure(
                    "persistence.sqlite.workers._receipt:mutate_worker_execution.<locals>.<lambda>",
                    &[],
                    mutate_worker_execution_lambda_2,
                    vec![
                        Param {
                            name: "holder",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "conn",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "sid",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "p",
                            kind: "",
                            default: None,
                        },
                    ],
                    &[],
                ),
            );
            new_1.all(&{ let new_2 = NewDict::default();
let mut each_3 = Each::of(world, &Val::tuple([text("turn.acquire"), text("turn.renew")])).await?;
while let Some(thing_4) = each_3.next(world).await? {
let name = thing_4;
new_2.put(name.clone(), world.closure("persistence.sqlite.workers._receipt:mutate_worker_execution.<locals>.<lambda>", &[], mutate_worker_execution_lambda_3, vec![Param { name: "holder", kind: "", default: None }, Param { name: "conn", kind: "", default: None }, Param { name: "sid", kind: "", default: None }, Param { name: "p", kind: "", default: None }, Param { name: "op", kind: "", default: Some(name.clone()) }], &[]));
}
new_2.done() }, world).await?;
            new_1.done()
        };
        call(
            world,
            "persistence.sqlite.workers._receipt:apply_worker_receipt",
            Args::new([holder.clone()])
                .with("epoch", epoch.clone())
                .with("execution_id", execution_id.get())
                .with("session_id", session_id.clone())
                .with("generation", generation.clone())
                .with("sequence", sequence.clone())
                .with("operation", operation.clone())
                .with("payload", payload.clone())
                .with("handlers", handlers.clone()),
        )
        .await
    })
}

/// `persistence.sqlite.workers._receipt:mutate_worker_execution.<locals>.<lambda>`
fn mutate_worker_execution_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let p = locals.take("p");
        let execution_id = locals.shared("execution_id");
        Ok(call(
            world,
            "persistence.sqlite.workers._receipt:annotation_page",
            Args::new([conn.clone(), execution_id.get(), p.clone()]),
        )
        .await?)
    })
}

/// `persistence.sqlite.workers._receipt:mutate_worker_execution.<locals>.<lambda>`
fn mutate_worker_execution_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let p = locals.take("p");
        Ok(call(
            world,
            "persistence.sqlite.workers._receipt:_worker_usage",
            Args::new([holder.clone(), conn.clone(), sid.clone(), p.clone()])
                .with("auxiliary", Val::Bool(true)),
        )
        .await?)
    })
}

/// `persistence.sqlite.workers._receipt:mutate_worker_execution.<locals>.<lambda>`
fn mutate_worker_execution_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let p = locals.take("p");
        let op_ = locals.take("op");
        Ok(call(
            world,
            "persistence.sqlite.workers._receipt:_worker_turn",
            Args::new([
                holder.clone(),
                conn.clone(),
                sid.clone(),
                p.clone(),
                op_.clone(),
            ]),
        )
        .await?)
    })
}

/// `persistence.sqlite.workers._receipt:apply_worker_receipt`
fn apply_worker_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.shared("holder");
        let epoch = locals.shared("epoch");
        let execution_id = locals.shared("execution_id");
        let session_id = locals.shared("session_id");
        let generation = locals.shared("generation");
        let sequence = locals.shared("sequence");
        let operation = locals.shared("operation");
        let payload = locals.take("payload");
        let handlers = locals.shared("handlers");
        let worker_receipt_assignment = Shared::of(
            world
                .look_up("persistence.sqlite.workers._compression:worker_receipt_assignment")
                .await?,
        );
        if (!is_same(
            &call(world, "builtins:type", Args::new([sequence.get()])).await?,
            &world.name("builtins:int")?,
        )) || (ordered(
            world,
            &sequence.get(),
            &Val::Int(1),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || !(world
                .is_instance(&operation.get(), &world.name("builtins:str")?)
                .await?)
            || (!contains(world, &handlers.get(), &operation.get()).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let encoded = Shared::of(
            call(
                world,
                "persistence.sqlite.workers._receipt:_json",
                Args::new([payload.clone()]),
            )
            .await?,
        );
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .call(
                        &encoded.get(),
                        "encode",
                        Args::new([text("utf-8")]).with("errors", text("surrogatepass")),
                    )
                    .await?]),
            )
            .await?,
            &world
                .look_up("persistence.sqlite.workers._receipt:RECEIPT_PAYLOAD_MAX_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let digest = Shared::of(
            call(
                world,
                "persistence.sqlite.workers._receipt:admission_fingerprint",
                Args::default()
                    .with("canonical_target", session_id.get())
                    .with("payload", {
                        let new_1 = NewDict::default();
                        new_1.put(text("operation"), operation.get());
                        new_1.put(
                            text("payload"),
                            call(world, "json:loads", Args::new([encoded.get()])).await?,
                        );
                        new_1.done()
                    }),
            )
            .await?,
        );
        let write = world.closure(
            "persistence.sqlite.workers._receipt:apply_worker_receipt.<locals>.write",
            &[],
            apply_worker_receipt_write,
            vec![Param {
                name: "conn",
                kind: "",
                default: None,
            }],
            &[
                ("digest", &digest),
                ("encoded", &encoded),
                ("epoch", &epoch),
                ("execution_id", &execution_id),
                ("generation", &generation),
                ("handlers", &handlers),
                ("holder", &holder),
                ("operation", &operation),
                ("sequence", &sequence),
                ("session_id", &session_id),
                ("worker_receipt_assignment", &worker_receipt_assignment),
            ],
        );
        world
            .call(
                &holder.get(),
                "_execute_write",
                Args::new([write.clone()]).with(
                    "patience_s",
                    world
                        .get(&holder.get(), "_TRANSCRIPT_WRITE_PATIENCE_S")
                        .await?,
                ),
            )
            .await
    })
}

/// `persistence.sqlite.workers._receipt:apply_worker_receipt.<locals>.write`
fn apply_worker_receipt_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let digest = locals.shared("digest");
        let encoded = locals.shared("encoded");
        let epoch = locals.shared("epoch");
        let execution_id = locals.shared("execution_id");
        let generation = locals.shared("generation");
        let handlers = locals.shared("handlers");
        let holder = locals.shared("holder");
        let operation = locals.shared("operation");
        let sequence = locals.shared("sequence");
        let session_id = locals.shared("session_id");
        let worker_receipt_assignment = locals.shared("worker_receipt_assignment");
        call(
            world,
            "persistence.sqlite.workers._receipt:_epoch",
            Args::new([conn.clone(), epoch.get()]),
        )
        .await?;
        let row = world
            .call(
                &worker_receipt_assignment.get(),
                "__call__",
                Args::new([
                    conn.clone(),
                    execution_id.get(),
                    session_id.get(),
                    generation.get(),
                    sequence.get(),
                    digest.get(),
                ]),
            )
            .await?;
        if !equal(
            world,
            &item(world, &row, &text("owner_epoch")).await?,
            &epoch.get(),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("stale_epoch")]),
                )
                .await?,
            )
            .await);
        }
        let old = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text(
                                "SELECT * FROM worker_receipts WHERE execution_id=? AND sequence=?",
                            ),
                            Val::tuple([execution_id.get(), sequence.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if !old.is_none() {
            if !equal(
                world,
                &item(world, &old, &text("payload_digest")).await?,
                &digest.get(),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._receipt:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            let retired_receipt = world
                .look_up("persistence.sqlite.workers._runtime_workers:retired_receipt")
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &retired_receipt,
                            "__call__",
                            Args::new([item(world, &old, &text("result_json")).await?]),
                        )
                        .await?,
                )
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.workers._receipt:AuthorityRefusal",
                        Args::new([text("stale_generation")]),
                    )
                    .await?,
                )
                .await);
            }
            if equal(world, &operation.get(), &text("receipt.annotations")).await? {
                return call(
                    world,
                    "persistence.sqlite.workers._receipt:annotation_page",
                    Args::new([
                        conn.clone(),
                        execution_id.get(),
                        call(world, "json:loads", Args::new([encoded.get()])).await?,
                    ])
                    .with("cache", Val::Bool(false)),
                )
                .await;
            }
            return call(
                world,
                "json:loads",
                Args::new([item(world, &old, &text("result_json")).await?]),
            )
            .await;
        }
        if !contains(
            world,
            &Val::tuple([text("registered"), text("running")]),
            &item(world, &row, &text("status")).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("stale_generation")]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
            world,
            &sequence.get(),
            &op(
                world,
                Op::Add,
                &item(world, &row, &text("last_sequence")).await?,
                &Val::Int(1),
            )
            .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let changes = world.get(&conn, "total_changes").await?;
        let result = world
            .call(
                &item(world, &handlers.get(), &operation.get()).await?,
                "__call__",
                Args::new([
                    holder.get(),
                    conn.clone(),
                    session_id.get(),
                    call(world, "json:loads", Args::new([encoded.get()])).await?,
                ]),
            )
            .await?;
        let changed = {
            let first_1 = Val::Bool(
                (!equal(world, &world.get(&conn, "total_changes").await?, &changes).await?)
                    && (!equal(world, &operation.get(), &text("receipt.annotations")).await?),
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(equal(world, &operation.get(), &text("execution.finish")).await?)
            }
        };
        let mut stored = Val::None;
        if equal(world, &operation.get(), &text("receipt.annotations")).await? {
            stored = call(
                world,
                "json:dumps",
                Args::new([{
                    let new_2 = NewDict::default();
                    new_2.put(
                        text("annotation_page"),
                        call(world, "json:loads", Args::new([encoded.get()])).await?,
                    );
                    new_2.done()
                }]),
            )
            .await?;
        } else {
            call(
                world,
                "persistence.sqlite.workers._receipt:drop_annotation_pages",
                Args::new([conn.clone(), execution_id.get()]),
            )
            .await?;
            stored = call(
                world,
                "json:dumps",
                Args::new([result.clone()])
                    .with("ensure_ascii", Val::Bool(true))
                    .with("allow_nan", Val::Bool(false)),
            )
            .await?;
        }
        let wire = call(
            world,
            "builtins:len",
            Args::new([call(
                world,
                "json:dumps",
                Args::new([call(
                    world,
                    "persistence.sqlite.workers._receipt:wire_result",
                    Args::new([result.clone(), operation.get()]),
                )
                .await?])
                .with("ensure_ascii", Val::Bool(true))
                .with("allow_nan", Val::Bool(false)),
            )
            .await?]),
        )
        .await?;
        if ordered(
            world,
            &wire,
            &world
                .look_up("persistence.sqlite.workers._receipt:RECEIPT_RESULT_MAX_BYTES")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.workers._receipt:AuthorityRefusal",
                    Args::new([text("receipt_result_too_large")])
                        .with("field", text("result"))
                        .with("detail", {
                            let mut shown_3 = String::new();
                            shown_3 += &shown(world, &operation.get(), ' ', "").await?;
                            shown_3.push_str(" reply ");
                            shown_3 += &shown(world, &wire, ' ', "").await?;
                            shown_3.push_str(" bytes");
                            Val::from(shown_3)
                        }),
                )
                .await?,
            )
            .await);
        }
        world.call(&conn, "execute", Args::new([text("INSERT INTO worker_receipts(execution_id,sequence,payload_digest,result_json) VALUES(?,?,?,?)"), Val::tuple([execution_id.get(), sequence.get(), digest.get(), stored.clone()])])).await?;
        world.call(&conn, "execute", Args::new([text("UPDATE worker_executions SET last_sequence=?,status=? WHERE execution_id=?"), Val::tuple([sequence.get(), if equal(world, &operation.get(), &text("execution.finish")).await? { text("terminal") } else { text("running") }, execution_id.get()])])).await?;
        if world.is_true(&changed).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE sessions SET runtime_revision=runtime_revision+1 WHERE id=?"),
                        Val::tuple([session_id.get()]),
                    ]),
                )
                .await?;
        }
        if equal(world, &operation.get(), &text("execution.finish")).await? {
            let compact_terminal_receipts = world
                .look_up("persistence.sqlite.workers._runtime_workers:compact_terminal_receipts")
                .await?;
            world
                .call(
                    &compact_terminal_receipts,
                    "__call__",
                    Args::new([conn.clone(), execution_id.get()])
                        .with("keep_detached_reservation", Val::Bool(true)),
                )
                .await?;
        }
        Ok(result.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.sqlite.workers._receipt:_page_key", page_key),
    code!(
        "persistence.sqlite.workers._receipt:drop_annotation_pages",
        drop_annotation_pages
    ),
    code!(
        "persistence.sqlite.workers._receipt:_split_pages",
        split_pages
    ),
    code!(
        "persistence.sqlite.workers._receipt:wire_result",
        wire_result
    ),
    code!(
        "persistence.sqlite.workers._receipt:annotation_page",
        annotation_page
    ),
    code!(
        "persistence.sqlite.workers._receipt:_worker_append",
        worker_append
    ),
    code!(
        "persistence.sqlite.workers._receipt:_worker_turn",
        worker_turn
    ),
    code!(
        "persistence.sqlite.workers._receipt:_worker_turn.<locals>.<lambda>",
        worker_turn_lambda
    ),
    code!(
        "persistence.sqlite.workers._receipt:_worker_usage",
        worker_usage
    ),
    code!(
        "persistence.sqlite.workers._receipt:_worker_finish",
        worker_finish
    ),
    code!(
        "persistence.sqlite.workers._receipt:_worker_tool_dispatch",
        worker_tool_dispatch
    ),
    code!(
        "persistence.sqlite.workers._receipt:worker_tool_dispatches",
        worker_tool_dispatches
    ),
    code!(
        "persistence.sqlite.workers._receipt:mutate_worker_execution",
        mutate_worker_execution
    ),
    code!(
        "persistence.sqlite.workers._receipt:apply_worker_receipt",
        apply_worker_receipt
    ),
    code!(
        "persistence.sqlite.workers._receipt:apply_worker_receipt.<locals>.write",
        apply_worker_receipt_write
    ),
];
