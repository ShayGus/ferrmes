//! `gateway.session_queue_batch` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_queue_batch:_viewer_key`
fn viewer_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let payload = item(world, &row, &text("payload")).await?;
        let display = {
            let first_1 = world
                .call(&payload, "get", Args::new([text("display_v1")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "gateway.session_queue_batch:is_viewer_input",
                    Args::new([row.clone()]),
                )
                .await?,
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(&payload, "get", Args::new([text("finite")]))
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &world
                        .call(&payload, "get", Args::new([text("unattended")]))
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &world
                        .call(&payload, "get", Args::new([text("hermes_launched")]))
                        .await?,
                )
                .await?
            || (contains(world, &payload, &text("kanban_card_v1")).await?)
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &item(world, &payload, &text("text")).await?,
                                    "lstrip",
                                    Args::default(),
                                )
                                .await?,
                            "startswith",
                            Args::new([text("/")]),
                        )
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &world
                        .call(&display, "get", Args::new([text("kind")]))
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &world
                        .call(&display, "get", Args::new([text("reply_to")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let cli = world
            .call(
                &payload,
                "get",
                Args::new([text("cli_turn_v1"), NewDict::default().done()]),
            )
            .await?;
        if contains(world, &cli, &text("model_override")).await? {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            item(world, &row, &text("principal_id")).await?,
            world
                .call(&payload, "get", Args::new([text("local_operator_v1")]))
                .await?,
            world
                .call(&payload, "get", Args::new([text("surface_v1")]))
                .await?,
            world
                .call(&cli, "get", Args::new([text("turn_author")]))
                .await?,
            world
                .call(&cli, "get", Args::new([text("clarify_batch")]))
                .await?,
        ]))
    })
}

/// `gateway.session_queue_batch:_native_key`
fn native_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live = locals.take("live");
        let row = locals.take("row");
        let native = world
            .call(
                &item(world, &row, &text("payload")).await?,
                "get",
                Args::new([text("native_text_v1"), NewDict::default().done()]),
            )
            .await?;
        if !world.is_true(&native).await?
            || (contains(world, &native, &text("webhook_delivery")).await?)
            || (contains(world, &native, &text("media")).await?)
            || (contains(world, &native, &text("message_type")).await?)
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &item(
                                        world,
                                        &item(world, &row, &text("payload")).await?,
                                        &text("text"),
                                    )
                                    .await?,
                                    "lstrip",
                                    Args::default(),
                                )
                                .await?,
                            "startswith",
                            Args::new([text("/")]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let simplenamespace = world.look_up("types:SimpleNamespace").await?;
        let reply_anchor_for_event = world
            .look_up("gateway.platforms.base:_reply_anchor_for_event")
            .await?;
        let anchor = world
            .call(
                &reply_anchor_for_event,
                "__call__",
                Args::new([world
                    .call(
                        &simplenamespace,
                        "__call__",
                        Args::default()
                            .with("source", world.get(&live, "source").await?)
                            .all_named(&item(world, &native, &text("event")).await?, world)
                            .await?,
                    )
                    .await?]),
            )
            .await?;
        let context = {
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&native, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !(!contains(world, &Val::tuple([text("timestamp"), text("event")]), &k).await?) {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        };
        let event = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &item(world, &native, &text("event")).await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let k = part_9;
                let v = part_10;
                if !(!contains(
                    world,
                    &Val::tuple([text("message_id"), text("platform_update_id")]),
                    &k,
                )
                .await?)
                {
                    continue;
                }
                new_6.put(k.clone(), v.clone());
            }
            new_6.done()
        };
        Ok(Val::tuple([
            item(world, &row, &text("principal_id")).await?,
            anchor.clone(),
            context.clone(),
            event.clone(),
        ]))
    })
}

/// `gateway.session_queue_batch:_kind`
fn kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live = locals.take("live");
        let row = locals.take("row");
        let descriptor = call(
            world,
            "gateway.session_queue_batch:automation_descriptor",
            Args::new([item(world, &row, &text("payload")).await?]),
        )
        .await?;
        if world.is_true(&descriptor).await? {
            if !contains(
                world,
                &world
                    .look_up("gateway.session_queue_batch:_NOTED_PRODUCERS")
                    .await?,
                &call(
                    world,
                    "gateway.session_queue_batch:_producer",
                    Args::new([item(world, &descriptor, &text("identity")).await?]),
                )
                .await?,
            )
            .await?
            {
                return Ok(Val::None);
            }
            if (equal(
                world,
                &world.get(&live, "source.platform").await?,
                &world
                    .get(
                        &world
                            .look_up("gateway.session_queue_batch:Platform")
                            .await?,
                        "LOCAL",
                    )
                    .await?,
            )
            .await?)
                && !(world
                    .is_true(&world.get(&live, "subscribers").await?)
                    .await?)
                && !(world
                    .is_true(
                        &world
                            .call(&descriptor, "get", Args::new([text("resumes_parent")]))
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(&descriptor, "get", Args::new([text("wakes_parent")]))
                                .await?,
                        )
                        .await?)
            {
                return Ok(Val::None);
            }
            return Ok(Val::tuple([
                text("result"),
                Val::tuple([
                    item(world, &row, &text("principal_id")).await?,
                    world
                        .call(&descriptor, "get", Args::new([text("turn_author")]))
                        .await?,
                    world
                        .call(
                            &world
                                .call(
                                    &item(world, &row, &text("payload")).await?,
                                    "get",
                                    Args::new([text("native_text_v1"), NewDict::default().done()]),
                                )
                                .await?,
                            "get",
                            Args::new([text("source")]),
                        )
                        .await?,
                ]),
            ]));
        }
        let key = if equal(
            world,
            &world.get(&live, "source.platform").await?,
            &world
                .get(
                    &world
                        .look_up("gateway.session_queue_batch:Platform")
                        .await?,
                    "LOCAL",
                )
                .await?,
        )
        .await?
        {
            call(
                world,
                "gateway.session_queue_batch:_viewer_key",
                Args::new([row.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "gateway.session_queue_batch:_native_key",
                Args::new([live.clone(), row.clone()]),
            )
            .await?
        };
        Ok(if !key.is_none() {
            Val::tuple([text("prompt"), key.clone()])
        } else {
            Val::None
        })
    })
}

/// `gateway.session_queue_batch:ready_batch`
fn ready_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let live = locals.take("live");
        let pending = locals.take("pending");
        let queued = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &pending).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !(equal(
                    world,
                    &item(world, &r, &text("status")).await?,
                    &text("queued"),
                )
                .await?)
                {
                    continue;
                }
                all_1.push(r.clone());
            }
            all_1
        });
        if {
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &queued).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let row_2 = thing_7;
                if (equal(
                    world,
                    &world
                        .call(&row_2, "get", Args::new([text("intent")]))
                        .await?,
                    &text("redirect"),
                )
                .await?)
                {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        } {
            return Ok(list(vec![]));
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([queued.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (equal(
                world,
                &world.get(&live, "source.platform").await?,
                &world
                    .get(
                        &world
                            .look_up("gateway.session_queue_batch:Platform")
                            .await?,
                        "API_SERVER",
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let [part_8, part_9] = unpack(
            world,
            &Val::tuple([NewDict::default().done(), list(vec![])]),
        )
        .await?;
        let keys = part_8;
        let batch = part_9;
        let mut size = Val::Int(0);
        let mut closed_by_user = Val::None;
        let mut media = Val::None;
        let mut validate_media_batch_size = Val::None;
        let mut each_10 = Each::of(world, &queued).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let row = thing_11;
            let kind = call(
                world,
                "gateway.session_queue_batch:_kind",
                Args::new([live.clone(), row.clone()]),
            )
            .await?;
            if !world.is_true(&kind).await?
                || world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("gateway.session_queue_batch:session_queue_hold")
                                    .await?,
                                "is_held",
                                Args::new([
                                    live.clone(),
                                    item(world, &row, &text("request_id")).await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?
            {
                break;
            }
            let [part_12, part_13] = unpack(world, &kind).await?;
            let name = part_12;
            let key = part_13;
            if (!contains(world, &keys, &name).await?) && world.is_true(&keys).await? {
                closed_by_user = world
                    .look_up("gateway.session_completion_notes:_closed_by_user")
                    .await?;
                if (!equal(
                    world,
                    &world.get(&live, "source.platform").await?,
                    &world
                        .get(
                            &world
                                .look_up("gateway.session_queue_batch:Platform")
                                .await?,
                            "LOCAL",
                        )
                        .await?,
                )
                .await?)
                    || (!(world
                        .is_true(&world.get(&live, "subscribers").await?)
                        .await?)
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &closed_by_user,
                                        "__call__",
                                        Args::new([
                                            authority.clone(),
                                            world.get(&ref_, "session_id").await?,
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?)
                {
                    break;
                }
            }
            if !equal(
                world,
                &world
                    .call(&keys, "setdefault", Args::new([name.clone(), key.clone()]))
                    .await?,
                &key,
            )
            .await?
            {
                break;
            }
            let mut done_14 = block(async {
                if world.is_true(&batch).await? {
                    world
                        .wait(
                            call(
                                world,
                                "gateway.session_queue_batch:_validate",
                                Args::new([
                                    authority.clone(),
                                    ref_.clone(),
                                    live.clone(),
                                    row.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                }
                if world
                    .is_true(&{
                        media = world
                            .call(
                                &item(world, &row, &text("payload")).await?,
                                "get",
                                Args::new([text("attachments_v1")]),
                            )
                            .await?;
                        media.clone()
                    })
                    .await?
                {
                    validate_media_batch_size = world
                        .look_up("gateway.session_ingress_media:validate_media_batch_size")
                        .await?;
                    size = change(
                        world,
                        Op::Add,
                        &size,
                        &call(
                            world,
                            "builtins:sum",
                            Args::new([list({
                                let mut all_15 = Vec::new();
                                let mut each_16 =
                                    Each::of(world, &item(world, &media, &text("media")).await?)
                                        .await?;
                                while let Some(thing_17) = each_16.next(world).await? {
                                    let item_ = thing_17;
                                    all_15.push(item(world, &item_, &text("size")).await?);
                                }
                                all_15
                            })]),
                        )
                        .await?,
                    )
                    .await?;
                    world
                        .call(
                            &validate_media_batch_size,
                            "__call__",
                            Args::new([list(vec![size.clone()])]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_18) = &done_14 {
                let error_18 = error_18.clone();
                if takes(
                    world,
                    &error_18,
                    &world
                        .look_up("gateway.session_queue_batch:AuthorityRefusal")
                        .await?,
                )
                .await?
                {
                    done_14 = block(async {
                        return Ok(Flow::Break);
                    })
                    .await;
                }
            }
            match done_14? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            world
                .call(&batch, "append", Args::new([row.clone()]))
                .await?;
        }
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([batch.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                batch.clone()
            } else {
                list(vec![])
            },
        )
    })
}

/// `gateway.session_queue_batch:claimed_goal_reply`
fn claimed_goal_reply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        if contains(world, &row, &text("goal_reply")).await? {
            return item(world, &row, &text("goal_reply")).await;
        }
        if world
            .is_true(
                &world
                    .call(&row, "get", Args::new([text("batch_ids")]))
                    .await?,
            )
            .await?
            || (!contains(world, &row, &text("seq")).await?)
        {
            return Ok(Val::tuple([]));
        }
        Ok(Val::tuple([Val::tuple([
            item(world, &row, &text("seq")).await?,
            item(
                world,
                &item(world, &row, &text("payload")).await?,
                &text("text"),
            )
            .await?,
        ])]))
    })
}

/// `gateway.session_queue_batch:compile_claim`
fn compile_claim(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claim = locals.take("claim");
        let batch = locals.take("batch");
        if !world.is_true(&claim).await? || !world.is_true(&batch).await? {
            return Ok(claim.clone());
        }
        let prompts = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &batch).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !(!(world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_queue_batch:automation_descriptor",
                            Args::new([item(world, &r, &text("payload")).await?]),
                        )
                        .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(r.clone());
            }
            all_1
        });
        let payload = call(
            world,
            "gateway.session_queue_batch:deepcopy",
            Args::new([item(
                world,
                &item(
                    world,
                    &{
                        let first_4 = prompts.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            batch.clone()
                        }
                    },
                    &Val::Int(0),
                )
                .await?,
                &text("payload"),
            )
            .await?]),
        )
        .await?;
        put_item(
            world,
            &payload,
            &text("text"),
            call(
                world,
                "gateway.session_queue_batch:_join",
                Args::new([batch.clone()]),
            )
            .await?,
        )
        .await?;
        if world.is_true(&prompts).await? {
            if {
                let mut found_6 = false;
                let mut each_8 = Each::of(world, &prompts).await?;
                'search_7: while let Some(thing_9) = each_8.next(world).await? {
                    let r = thing_9;
                    if (contains(
                        world,
                        &world
                            .call(
                                &item(world, &r, &text("payload")).await?,
                                "get",
                                Args::new([text("cli_turn_v1"), NewDict::default().done()]),
                            )
                            .await?,
                        &text("api_text"),
                    )
                    .await?)
                    {
                        found_6 = true;
                        break 'search_7;
                    }
                }
                found_6
            } {
                let new_5 = call(
                    world,
                    "gateway.session_queue_batch:_join",
                    Args::new([batch.clone()]).with("api", Val::Bool(true)),
                )
                .await?;
                put_item(
                    world,
                    &world
                        .call(
                            &payload,
                            "setdefault",
                            Args::new([text("cli_turn_v1"), NewDict::default().done()]),
                        )
                        .await?,
                    &text("api_text"),
                    new_5,
                )
                .await?;
            }
            let attachments = list({
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(world, &prompts).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let r = thing_12;
                    if !(contains(
                        world,
                        &item(world, &r, &text("payload")).await?,
                        &text("attachments_v1"),
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_10.push(
                        item(
                            world,
                            &item(world, &r, &text("payload")).await?,
                            &text("attachments_v1"),
                        )
                        .await?,
                    );
                }
                all_10
            });
            if world.is_true(&attachments).await? {
                put_item(world, &payload, &text("attachments_v1"), {
                    let new_13 = NewDict::default();
                    let mut each_14 =
                        Each::of(world, &Val::tuple([text("media"), text("media_types")])).await?;
                    while let Some(thing_15) = each_14.next(world).await? {
                        let key = thing_15;
                        new_13.put(
                            key.clone(),
                            list({
                                let mut all_16 = Vec::new();
                                let mut each_17 = Each::of(world, &attachments).await?;
                                while let Some(thing_18) = each_17.next(world).await? {
                                    let item_ = thing_18;
                                    let mut each_19 =
                                        Each::of(world, &item(world, &item_, &key).await?).await?;
                                    while let Some(thing_20) = each_19.next(world).await? {
                                        let part = thing_20;
                                        all_16.push(part.clone());
                                    }
                                }
                                all_16
                            }),
                        );
                    }
                    new_13.done()
                })
                .await?;
            }
        } else {
            let descriptors = list({
                let mut all_21 = Vec::new();
                let mut each_22 = Each::of(world, &batch).await?;
                while let Some(thing_23) = each_22.next(world).await? {
                    let r = thing_23;
                    all_21.push(
                        call(
                            world,
                            "gateway.session_queue_batch:automation_descriptor",
                            Args::new([item(world, &r, &text("payload")).await?]),
                        )
                        .await?,
                    );
                }
                all_21
            });
            let merged = call(
                world,
                "gateway.session_queue_batch:automation_descriptor",
                Args::new([payload.clone()]),
            )
            .await?;
            put_item(
                world,
                &merged,
                &text("identities"),
                call(
                    world,
                    "builtins:sorted",
                    Args::new([set(world, {
                        let mut all_24 = Vec::new();
                        let mut each_25 = Each::of(world, &descriptors).await?;
                        while let Some(thing_26) = each_25.next(world).await? {
                            let d = thing_26;
                            let mut each_27 = Each::of(
                                world,
                                &world
                                    .call(
                                        &d,
                                        "get",
                                        Args::new([
                                            text("identities"),
                                            list(vec![item(world, &d, &text("identity")).await?]),
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_28) = each_27.next(world).await? {
                                let i = thing_28;
                                all_24.push(i.clone());
                            }
                        }
                        all_24
                    })
                    .await?]),
                )
                .await?,
            )
            .await?;
            if contains(world, &merged, &text("display_kind")).await? {
                put_item(world, &merged, &text("display_text"), {
                    let mut shown_29 = String::new();
                    shown_29 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([item(world, &merged, &text("identities")).await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_29.push_str(" background results");
                    Val::from(shown_29)
                })
                .await?;
            }
            if {
                let mut found_30 = false;
                let mut each_32 = Each::of(world, &descriptors).await?;
                'search_31: while let Some(thing_33) = each_32.next(world).await? {
                    let d = thing_33;
                    if (!equal(
                        world,
                        &world
                            .call(&d, "get", Args::new([text("notification_category")]))
                            .await?,
                        &text("diagnostic"),
                    )
                    .await?)
                    {
                        found_30 = true;
                        break 'search_31;
                    }
                }
                found_30
            } {
                world
                    .call(
                        &merged,
                        "pop",
                        Args::new([text("notification_category"), Val::None]),
                    )
                    .await?;
            }
            let mut each_34 = Each::of(
                world,
                &Val::tuple([text("resumes_parent"), text("wakes_parent")]),
            )
            .await?;
            while let Some(thing_35) = each_34.next(world).await? {
                let flag = thing_35;
                if {
                    let mut found_36 = false;
                    let mut each_38 = Each::of(world, &descriptors).await?;
                    'search_37: while let Some(thing_39) = each_38.next(world).await? {
                        let d = thing_39;
                        if (world
                            .is_true(&world.call(&d, "get", Args::new([flag.clone()])).await?)
                            .await?)
                        {
                            found_36 = true;
                            break 'search_37;
                        }
                    }
                    found_36
                } {
                    put_item(world, &merged, &flag, Val::Bool(true)).await?;
                }
            }
            if {
                let mut found_40 = false;
                let mut each_42 = Each::of(world, &descriptors).await?;
                'search_41: while let Some(thing_43) = each_42.next(world).await? {
                    let d = thing_43;
                    if (world
                        .is_true(
                            &world
                                .call(&d, "get", Args::new([text("resumes_parent")]))
                                .await?,
                        )
                        .await?
                        && !(world
                            .is_true(
                                &world
                                    .call(&d, "get", Args::new([text("wakes_parent")]))
                                    .await?,
                            )
                            .await?))
                    {
                        found_40 = true;
                        break 'search_41;
                    }
                }
                found_40
            } {
                world
                    .call(&merged, "pop", Args::new([text("wakes_parent"), Val::None]))
                    .await?;
            }
        }
        call(
            world,
            "builtins:dict",
            Args::new([claim.clone()])
                .with("payload", payload.clone())
                .with(
                    "batch_ids",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_44 = Vec::new();
                            let mut each_45 = Each::of(
                                world,
                                &item(
                                    world,
                                    &batch,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_46) = each_45.next(world).await? {
                                let r = thing_46;
                                all_44.push(item(world, &r, &text("admission_id")).await?);
                            }
                            all_44
                        })]),
                    )
                    .await?,
                )
                .with(
                    "goal_reply",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([list({
                            let mut all_47 = Vec::new();
                            let mut each_48 = Each::of(world, &prompts).await?;
                            while let Some(thing_49) = each_48.next(world).await? {
                                let r = thing_49;
                                all_47.push(Val::tuple([
                                    item(world, &r, &text("seq")).await?,
                                    item(
                                        world,
                                        &item(world, &r, &text("payload")).await?,
                                        &text("text"),
                                    )
                                    .await?,
                                ]));
                            }
                            all_47
                        })]),
                    )
                    .await?,
                )
                .with(
                    "submission_ids",
                    list({
                        let mut all_50 = Vec::new();
                        let mut each_51 = Each::of(world, &prompts).await?;
                        while let Some(thing_52) = each_51.next(world).await? {
                            let r = thing_52;
                            if !(world
                                .is_true(
                                    &call(
                                        world,
                                        "gateway.session_queue_batch:is_viewer_input",
                                        Args::new([r.clone()]),
                                    )
                                    .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_50.push(item(world, &r, &text("request_id")).await?);
                        }
                        all_50
                    }),
                ),
        )
        .await
    })
}

/// `gateway.session_queue_batch:unknown_group`
fn unknown_group(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let ref_ = locals.take("ref");
        let admission_id = locals.take("admission_id");
        let generation = locals.take("generation");
        let records = world
            .wait(
                world
                    .call(
                        &world.get(&store, "aio.admissions").await?,
                        "list",
                        Args::default().with("session_id", world.get(&ref_, "session_id").await?),
                    )
                    .await?,
            )
            .await?;
        let members = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &records).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !((equal(world, &world.get(&r, "status").await?, &text("unknown")).await?)
                    && (equal(world, &world.get(&r, "generation").await?, &generation).await?))
                {
                    continue;
                }
                all_1.push(r.clone());
            }
            all_1
        });
        let requested = {
            let mut found_4 = None;
            let mut each_6 = Each::of(world, &members).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let r = thing_7;
                if !(equal(world, &world.get(&r, "admission_id").await?, &admission_id).await?) {
                    continue;
                }
                found_4 = Some(r.clone());
                break 'search_5;
            }
            match found_4 {
                Some(found_4) => found_4,
                None => Val::None,
            }
        };
        if requested.is_none() {
            return Ok(list(vec![]));
        }
        Ok(list({
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(world, &members).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let r = thing_10;
                if !(equal(
                    world,
                    &world.get(&r, "owner_epoch").await?,
                    &world.get(&requested, "owner_epoch").await?,
                )
                .await?)
                {
                    continue;
                }
                all_8.push(r.clone());
            }
            all_8
        }))
    })
}

/// `gateway.session_queue_batch:_refresh_resumes`
fn refresh_resumes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let store = locals.take("store");
        let ref_ = locals.take("ref");
        let rows = locals.take("rows");
        let path = world.look_up("pathlib:Path").await?;
        let profile_runtime_scope = world.look_up("gateway.run:_profile_runtime_scope").await?;
        let physical_target = world
            .look_up("gateway.session_ancillary:physical_target")
            .await?;
        let refresh_resume = world
            .look_up("hermes_cli.goal_command:refresh_resume")
            .await?;
        let goalmanager = world.look_up("hermes_cli.goals:GoalManager").await?;
        let scope_1 = world
            .call(
                &profile_runtime_scope,
                "__call__",
                Args::new([world
                    .call(
                        &path,
                        "__call__",
                        Args::new([world.get(&authority, "profile_id").await?]),
                    )
                    .await?])
                .with("hydrate_secrets", Val::Bool(false)),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mgr = world
                .call(
                    &goalmanager,
                    "__call__",
                    Args::new([world
                        .call(
                            &world.get(&store, "lineage").await?,
                            "tip",
                            Args::new([world
                                .call(
                                    &physical_target,
                                    "__call__",
                                    Args::new([authority.clone(), ref_.clone()]),
                                )
                                .await?]),
                        )
                        .await?]),
                )
                .await?;
            let mut token = Val::None;
            let mut api = Val::None;
            let mut each_3 = Each::of(world, &rows).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let row = thing_4;
                let payload = item(world, &row, &text("payload")).await?;
                let cli = world
                    .call(
                        &payload,
                        "get",
                        Args::new([text("cli_turn_v1"), NewDict::default().done()]),
                    )
                    .await?;
                if !(world
                    .is_true(&{
                        token = world
                            .call(&cli, "pop", Args::new([text("goal_resume"), Val::None]))
                            .await?;
                        token.clone()
                    })
                    .await?)
                {
                    continue;
                }
                let original = item(world, &payload, &text("text")).await?;
                let resolved = world
                    .call(
                        &refresh_resume,
                        "__call__",
                        Args::new([mgr.clone(), original.clone(), token.clone()]).with(
                            "media",
                            call(
                                world,
                                "builtins:bool",
                                Args::new([world
                                    .call(&payload, "get", Args::new([text("attachments_v1")]))
                                    .await?]),
                            )
                            .await?,
                        ),
                    )
                    .await?;
                if resolved.is_none() {
                    return Ok(Flow::Return(
                        item(world, &row, &text("admission_id")).await?,
                    ));
                }
                put_item(world, &payload, &text("text"), resolved.clone()).await?;
                if world
                    .is_true(&{
                        api = world
                            .call(&cli, "get", Args::new([text("api_text")]))
                            .await?;
                        api.clone()
                    })
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&api, "startswith", Args::new([original.clone()]))
                                .await?,
                        )
                        .await?
                {
                    put_item(
                        world,
                        &cli,
                        &text("api_text"),
                        op(
                            world,
                            Op::Add,
                            &resolved,
                            &item(
                                world,
                                &api,
                                &slice(
                                    world,
                                    call(world, "builtins:len", Args::new([original.clone()]))
                                        .await?,
                                    Val::None,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "gateway.session_queue_batch:compile_claim",
            Args::new([
                item(world, &rows, &Val::Int(0)).await?,
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    rows.clone()
                } else {
                    list(vec![])
                },
            ]),
        )
        .await
    })
}

/// `gateway.session_queue_batch:claim_ready`
fn claim_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let store = locals.shared("store");
        let ref_ = locals.shared("ref");
        let live = locals.shared("live");
        let prepared = locals.shared("prepared");
        let batch = locals.shared("batch");
        let admission_row = Shared::of(
            world
                .look_up("gateway.session_authority:admission_row")
                .await?,
        );
        let tracked_write = world
            .look_up("gateway.session_runtime_workers:tracked_write")
            .await?;
        let resumes = Shared::of({
            let first_6 = prepared.get();
            if world.is_true(&first_6).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &{
                        let first_5 = batch.get();
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            list(vec![prepared.get()])
                        }
                    })
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let r = thing_4;
                        if (world
                            .is_true(
                                &world
                                    .call(
                                        &world
                                            .call(
                                                &item(world, &r, &text("payload")).await?,
                                                "get",
                                                Args::new([
                                                    text("cli_turn_v1"),
                                                    NewDict::default().done(),
                                                ]),
                                            )
                                            .await?,
                                        "get",
                                        Args::new([text("goal_resume")]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_6
            }
        });
        if world.is_true(&resumes.get()).await? {
            prepared.set(
                world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([
                                world
                                    .look_up("gateway.session_queue_batch:_refresh_resumes")
                                    .await?,
                                authority.get(),
                                store.get(),
                                ref_.get(),
                                call(
                                    world,
                                    "gateway.session_queue_batch:deepcopy",
                                    Args::new([{
                                        let first_7 = batch.get();
                                        if world.is_true(&first_7).await? {
                                            first_7
                                        } else {
                                            list(vec![prepared.get()])
                                        }
                                    }]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            );
            if world
                .is_instance(&prepared.get(), &world.name("builtins:str")?)
                .await?
            {
                world
                    .wait(
                        world
                            .call(
                                &authority.get(),
                                "_refuse_head",
                                Args::new([ref_.get(), prepared.get(), text("stale_goal_resume")]),
                            )
                            .await?,
                    )
                    .await?;
                return Ok(Val::Bool(false));
            }
        }
        let new_8 = Val::Bool(false);
        world.set(&live.get(), "rescan", new_8).await?;
        let head = Shared::of(if !prepared.get().is_none() {
            item(world, &prepared.get(), &text("admission_id")).await?
        } else {
            Val::None
        });
        let followers = Shared::of(Val::None);
        let stamp = world.closure(
            "gateway.session_queue_batch:claim_ready.<locals>.stamp",
            &["async"],
            claim_ready_stamp,
            vec![Param {
                name: "claimed",
                kind: "",
                default: None,
            }],
            &[
                ("admission_row", &admission_row),
                ("authority", &authority),
                ("batch", &batch),
                ("followers", &followers),
                ("live", &live),
                ("prepared", &prepared),
                ("ref", &ref_),
                ("resumes", &resumes),
                ("store", &store),
            ],
        );
        followers.set(
            world
                .call(
                    &{
                        let first_9 = prepared.get();
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("batch_ids"), Val::tuple([])]),
                )
                .await?,
        );
        world
            .wait(
                world
                    .call(
                        &tracked_write,
                        "__call__",
                        Args::new([
                            authority.get(),
                            world.closure(
                                "gateway.session_queue_batch:claim_ready.<locals>.<lambda>",
                                &[],
                                claim_ready_lambda,
                                vec![],
                                &[
                                    ("authority", &authority),
                                    ("followers", &followers),
                                    ("head", &head),
                                    ("ref", &ref_),
                                    ("store", &store),
                                ],
                            ),
                        ])
                        .with("then", stamp.clone())
                        .with("runner", world.get(&store.get(), "aio.call").await?),
                    )
                    .await?,
            )
            .await
    })
}

/// `gateway.session_queue_batch:claim_ready.<locals>.stamp`
fn claim_ready_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claimed = locals.take("claimed");
        let admission_row = locals.shared("admission_row");
        let authority = locals.shared("authority");
        let batch = locals.shared("batch");
        let followers = locals.shared("followers");
        let live = locals.shared("live");
        let prepared = locals.shared("prepared");
        let ref_ = locals.shared("ref");
        let resumes = locals.shared("resumes");
        let store = locals.shared("store");
        if world.is_true(&claimed).await? {
            let mut done_1 = block(async {
                world
                    .call(&authority.get(), "_require_admission_open", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &world
                        .look_up("gateway.session_queue_batch:AuthorityRefusal")
                        .await?,
                )
                .await?
                {
                    done_1 = block(async {
                        world
                            .wait(
                                world
                                    .call(
                                        &authority.get(),
                                        "_return_claim",
                                        Args::new([store.get(), claimed.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                        return Err(error_2.clone());
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("gateway.session_queue_batch:session_queue_hold")
                                .await?,
                            "is_held",
                            Args::new([live.get(), world.get(&claimed, "request_id").await?]),
                        )
                        .await?,
                )
                .await?
                || {
                    let mut found_3 = false;
                    let mut each_5 = Each::of(world, &batch.get()).await?;
                    'search_4: while let Some(thing_6) = each_5.next(world).await? {
                        let r = thing_6;
                        if (world
                            .is_true(
                                &world
                                    .call(
                                        &world
                                            .look_up(
                                                "gateway.session_queue_batch:session_queue_hold",
                                            )
                                            .await?,
                                        "is_held",
                                        Args::new([
                                            live.get(),
                                            item(world, &r, &text("request_id")).await?,
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            found_3 = true;
                            break 'search_4;
                        }
                    }
                    found_3
                }
            {
                world
                    .wait(
                        world
                            .call(
                                &authority.get(),
                                "_return_claim",
                                Args::new([store.get(), claimed.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                world
                    .call(
                        &authority.get(),
                        "_publish_pending",
                        Args::new([ref_.get()]),
                    )
                    .await?;
                return Ok(text("held"));
            }
        }
        let row = if world.is_true(&claimed).await? {
            world
                .call(
                    &admission_row.get(),
                    "__call__",
                    Args::new([claimed.clone()]),
                )
                .await?
        } else {
            claimed.clone()
        };
        if world.is_true(&row).await?
            && world.is_true(&resumes.get()).await?
            && !world.is_true(&batch.get()).await?
        {
            put_item(
                world,
                &row,
                &text("payload"),
                item(world, &prepared.get(), &text("payload")).await?,
            )
            .await?;
        }
        if world.is_true(&row).await? && world.is_true(&batch.get()).await? {
            world
                .call(
                    &row,
                    "update",
                    Args::default()
                        .with(
                            "payload",
                            item(world, &prepared.get(), &text("payload")).await?,
                        )
                        .with("batch_ids", followers.get())
                        .with(
                            "goal_reply",
                            item(world, &prepared.get(), &text("goal_reply")).await?,
                        )
                        .with(
                            "batch_rows",
                            list({
                                let mut all_7 = Vec::new();
                                let mut each_8 =
                                    Each::of(world, &world.get(&claimed, "batch").await?).await?;
                                while let Some(thing_9) = each_8.next(world).await? {
                                    let member = thing_9;
                                    all_7.push(
                                        world
                                            .call(
                                                &admission_row.get(),
                                                "__call__",
                                                Args::new([member.clone()]),
                                            )
                                            .await?,
                                    );
                                }
                                all_7
                            }),
                        )
                        .with(
                            "submission_ids",
                            item(world, &prepared.get(), &text("submission_ids")).await?,
                        ),
                )
                .await?;
        }
        world
            .call(
                &authority.get(),
                "_stamp_claim",
                Args::new([ref_.get(), live.get(), row.clone()]),
            )
            .await
    })
}

/// `gateway.session_queue_batch:claim_ready.<locals>.<lambda>`
fn claim_ready_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let followers = locals.shared("followers");
        let head = locals.shared("head");
        let ref_ = locals.shared("ref");
        let store = locals.shared("store");
        Ok(world
            .call(
                &world.get(&store.get(), "admissions").await?,
                "claim",
                Args::default()
                    .with("epoch", world.get(&authority.get(), "epoch").await?)
                    .with("session_id", world.get(&ref_.get(), "session_id").await?)
                    .with(
                        "gate",
                        world
                            .call(&authority.get(), "gate_refusal", Args::default())
                            .await?,
                    )
                    .with("head", head.get())
                    .all_named(
                        &if world.is_true(&followers.get()).await? {
                            {
                                let new_1 = NewDict::default();
                                new_1.put(text("batch"), followers.get());
                                new_1.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?,
            )
            .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_queue_batch:_viewer_key", viewer_key),
    code!("gateway.session_queue_batch:_native_key", native_key),
    code!("gateway.session_queue_batch:_kind", kind),
    code!("gateway.session_queue_batch:ready_batch", ready_batch),
    code!(
        "gateway.session_queue_batch:claimed_goal_reply",
        claimed_goal_reply
    ),
    code!("gateway.session_queue_batch:compile_claim", compile_claim),
    code!("gateway.session_queue_batch:unknown_group", unknown_group),
    code!(
        "gateway.session_queue_batch:_refresh_resumes",
        refresh_resumes
    ),
    code!("gateway.session_queue_batch:claim_ready", claim_ready),
];
