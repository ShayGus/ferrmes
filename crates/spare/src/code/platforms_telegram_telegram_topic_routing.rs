//! `plugins.platforms.telegram.telegram_topic_routing` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._admit_topic_follow`
fn telegram_topic_routing_mixin_admit_topic_follow(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let message_id = call(
            world,
            "builtins:getattr",
            Args::new([message.clone(), text("message_id"), Val::None]),
        )
        .await?;
        if (!equal(
            world,
            &world
                .call(
                    &this,
                    "_chat_type_str",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([message.clone(), text("chat"), Val::None]),
                    )
                    .await?]),
                )
                .await?,
            &text("private"),
        )
        .await?)
            || message_id.is_none()
        {
            return Ok(Val::None);
        }
        let decided = world
            .call(
                &world.get(&this, "__dict__").await?,
                "setdefault",
                Args::new([text("_topic_follow_decisions"), NewDict::default().done()]),
            )
            .await?;
        let ident = Val::tuple([
            world
                .call(&this, "_chat_id_str", Args::new([message.clone()]))
                .await?,
            message_id.clone(),
        ]);
        if !contains(world, &decided, &ident).await? {
            while ordered(
                world,
                &call(world, "builtins:len", Args::new([decided.clone()])).await?,
                &world.get(&this, "_NEW_TOPIC_DECISIONS_CAP").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                remove_item(
                    world,
                    &decided,
                    &call(
                        world,
                        "builtins:next",
                        Args::new([
                            call(world, "builtins:iter", Args::new([decided.clone()])).await?
                        ]),
                    )
                    .await?,
                )
                .await?;
            }
            put_item(
                world,
                &decided,
                &ident,
                world
                    .call(&this, "_decide_topic_follow", Args::new([message.clone()]))
                    .await?,
            )
            .await?;
        }
        item(world, &decided, &ident).await
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._decide_topic_follow`
fn telegram_topic_routing_mixin_decide_topic_follow(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([message.clone(), text("from_user"), Val::None]),
                )
                .await?,
                world
                    .call(&this, "_sent_at", Args::new([message.clone()]))
                    .await?,
            ]),
        )
        .await?;
        let sender = part_1;
        let sent_at = part_2;
        let thread_id = call(
            world,
            "builtins:getattr",
            Args::new([message.clone(), text("message_thread_id"), Val::None]),
        )
        .await?;
        if sender.is_none() || sent_at.is_none() {
            return Ok(Val::None);
        }
        let pending = Shared::of(
            world
                .call(
                    &world.get(&this, "__dict__").await?,
                    "setdefault",
                    Args::new([text("_pending_created_topics"), NewDict::default().done()]),
                )
                .await?,
        );
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                Val::tuple([
                    world
                        .call(&this, "_chat_id_str", Args::new([message.clone()]))
                        .await?,
                    world
                        .call(&this, "_creator_key", Args::new([message.clone()]))
                        .await?,
                ]),
                call(world, "time:monotonic", Args::default()).await?,
            ]),
        )
        .await?;
        let key = part_3;
        let now = part_4;
        if !call(
            world,
            "builtins:getattr",
            Args::new([message.clone(), text("forum_topic_created"), Val::None]),
        )
        .await?
        .is_none()
        {
            if thread_id.is_none()
                || matches!(
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([sender.clone(), text("is_bot"), Val::Bool(false)])
                    )
                    .await?,
                    Val::Bool(true)
                )
                || !(world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "_is_user_authorized_from_message",
                                Args::new([message.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Val::None);
            }
            let mut each_5 = Each::of(
                world,
                &list({
                    let mut all_7 = Vec::new();
                    let mut each_8 = Each::of(
                        world,
                        &world.call(&pending.get(), "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let [part_10, part_11] = unpack(world, &thing_9).await?;
                        let k = part_10;
                        let rec = part_11;
                        if !(ordered(
                            world,
                            &op(
                                world,
                                Op::Sub,
                                &now,
                                &item(world, &rec, &Val::Int(2)).await?,
                            )
                            .await?,
                            &world.get(&this, "_NEW_TOPIC_RECORD_TTL_SECONDS").await?,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_7.push(k.clone());
                    }
                    all_7
                }),
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let stale = thing_6;
                remove_item(world, &pending.get(), &stale).await?;
            }
            while ordered(
                world,
                &call(world, "builtins:len", Args::new([pending.get()])).await?,
                &world.get(&this, "_NEW_TOPIC_OPENER_MAX_PENDING").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                remove_item(world, &pending.get(), &call(world, "builtins:min", Args::new([pending.get()]).with("key", world.closure("plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._decide_topic_follow.<locals>.<lambda>", &[], telegram_topic_routing_mixin_decide_topic_follow_lambda, vec![Param { name: "k", kind: "", default: None }], &[("pending", &pending)]))).await?).await?;
            }
            let new_12 = Val::tuple([
                call(world, "builtins:str", Args::new([thread_id.clone()])).await?,
                sent_at.clone(),
                now.clone(),
            ]);
            put_item(world, &pending.get(), &key, new_12).await?;
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.telegram_topic_routing:logger")
                        .await?,
                    "debug",
                    Args::new([
                        text("[%s] Recorded new Telegram topic %s (chat=%s)"),
                        world.get(&this, "name").await?,
                        thread_id.clone(),
                        item(world, &key, &Val::Int(0)).await?,
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let record = world
            .call(&pending.get(), "get", Args::new([key.clone()]))
            .await?;
        if record.is_none()
            || (ordered(
                world,
                &sent_at,
                &item(world, &record, &Val::Int(1)).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        remove_item(world, &pending.get(), &key).await?;
        if !thread_id.is_none()
            || (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &sent_at,
                    &item(world, &record, &Val::Int(1)).await?,
                )
                .await?,
                &world.get(&this, "_NEW_TOPIC_FOLLOW_SECONDS").await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let new_13 = Val::tuple([
            item(world, &record, &Val::Int(0)).await?,
            sent_at.clone(),
            now.clone(),
        ]);
        put_item(world, &pending.get(), &key, new_13).await?;
        world
            .call(
                &world
                    .look_up("plugins.platforms.telegram.telegram_topic_routing:logger")
                    .await?,
                "info",
                Args::new([
                    text("[%s] Thread-less message %s adopted by new Telegram topic %s (chat=%s)"),
                    world.get(&this, "name").await?,
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([message.clone(), text("message_id"), text("?")]),
                    )
                    .await?,
                    item(world, &record, &Val::Int(0)).await?,
                    item(world, &key, &Val::Int(0)).await?,
                ]),
            )
            .await?;
        item(world, &record, &Val::Int(0)).await
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._decide_topic_follow.<locals>.<lambda>`
fn telegram_topic_routing_mixin_decide_topic_follow_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let k = locals.take("k");
        let pending = locals.shared("pending");
        Ok(item(world, &item(world, &pending.get(), &k).await?, &Val::Int(2)).await?)
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._topic_gates_pass`
fn telegram_topic_routing_mixin_topic_gates_pass(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let thread_id = locals.take("thread_id");
        let warn_non_numeric = locals.take("warn_non_numeric");
        let message = locals.take("message");
        let allowed_topics = world
            .call(&this, "_telegram_allowed_topics", Args::default())
            .await?;
        if world.is_true(&allowed_topics).await?
            && (!contains(
                world,
                &allowed_topics,
                &world
                    .call(
                        &this,
                        "_topic_id_or_general",
                        Args::new([thread_id.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &this,
                    "_log_topic_gate_drop",
                    Args::new([
                        message.clone(),
                        thread_id.clone(),
                        text("allowed_topics"),
                        call(
                            world,
                            "builtins:sorted",
                            Args::new([allowed_topics.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        if !thread_id.is_none() {
            let mut done_1 = block(async {
                if contains(
                    world,
                    &world
                        .call(&this, "_telegram_ignored_threads", Args::default())
                        .await?,
                    &call(world, "builtins:int", Args::new([thread_id.clone()])).await?,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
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
                        if !world.is_true(&warn_non_numeric).await? {
                            return Ok(Flow::Return(Val::Bool(false)));
                        }
                        world
                            .call(
                                &world
                                    .look_up(
                                        "plugins.platforms.telegram.telegram_topic_routing:logger",
                                    )
                                    .await?,
                                "warning",
                                Args::new([
                                    text(
                                        "[%s] Ignoring non-numeric Telegram message_thread_id: %r",
                                    ),
                                    world.get(&this, "name").await?,
                                    thread_id.clone(),
                                ]),
                            )
                            .await?;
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
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._log_topic_gate_drop`
fn telegram_topic_routing_mixin_log_topic_gate_drop(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let thread_id = locals.take("thread_id");
        let gate = locals.take("gate");
        let allowed = locals.take("allowed");
        let logged = world
            .call(
                &world.get(&this, "__dict__").await?,
                "setdefault",
                Args::new([
                    text("_topic_gate_drops_logged"),
                    call(world, "builtins:set", Args::default()).await?,
                ]),
            )
            .await?;
        let key = Val::tuple([
            world
                .call(&this, "_chat_id_str", Args::new([message.clone()]))
                .await?,
            world
                .call(
                    &this,
                    "_topic_id_or_general",
                    Args::new([thread_id.clone()]),
                )
                .await?,
        ]);
        if contains(world, &logged, &key).await? {
            return Ok(Val::None);
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([logged.clone()])).await?,
            &world.get(&this, "_NEW_TOPIC_OPENER_MAX_PENDING").await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world.call(&logged, "clear", Args::default()).await?;
        }
        world.call(&logged, "add", Args::new([key.clone()])).await?;
        world.call(&world.look_up("plugins.platforms.telegram.telegram_topic_routing:logger").await?, "info", Args::new([text("[%s] Ignoring messages in chat %s topic %s: not in %s %s (a message without message_thread_id counts as the General topic 1)"), world.get(&this, "name").await?, item(world, &key, &Val::Int(0)).await?, item(world, &key, &Val::Int(1)).await?, gate.clone(), allowed.clone()])).await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._is_ignored_root_dm`
fn telegram_topic_routing_mixin_is_ignored_root_dm(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let is_command = locals.take("is_command");
        let lobby = if world.is_true(&is_command).await? {
            Val::None
        } else {
            world
                .call(&this, "_root_lobby_key", Args::new([message.clone()]))
                .await?
        };
        Ok(Val::Bool(
            !lobby.is_none()
                && (world
                    .call(&this, "_admit_topic_follow", Args::new([message.clone()]))
                    .await?
                    .is_none())
                && !(world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "_continues_lobby_split",
                                Args::new([message.clone(), lobby.clone()]),
                            )
                            .await?,
                    )
                    .await?),
        ))
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._root_lobby_key`
fn telegram_topic_routing_mixin_root_lobby_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "config.extra").await?,
                        "get",
                        Args::new([text("ignore_root_dm"), Val::Bool(false)]),
                    )
                    .await?,
            )
            .await?)
            || (!world
                .call(
                    &this,
                    "_effective_message_thread_id",
                    Args::new([message.clone()]),
                )
                .await?
                .is_none())
            || (!contains(
                world,
                &world.get(&this, "_dm_topic_chat_ids").await?,
                &world
                    .call(&this, "_chat_id_str", Args::new([message.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            world
                .call(&this, "_chat_id_str", Args::new([message.clone()]))
                .await?,
            world
                .call(&this, "_creator_key", Args::new([message.clone()]))
                .await?,
        ]))
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._continues_lobby_split`
fn telegram_topic_routing_mixin_continues_lobby_split(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let lobby = locals.take("lobby");
        Ok({
            let first_5 = call(
                world,
                "builtins:bool",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([message.clone(), text("text"), Val::None]),
                )
                .await?]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .call(
                                &world.get(&this, "_pending_text_batches").await?,
                                "values",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let event = thing_4;
                        if ((equal(
                            world,
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([event.clone(), text("_lobby_split_owner"), Val::None]),
                            )
                            .await?,
                            &lobby,
                        )
                        .await?)
                            && (ordered(
                                world,
                                &call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        event.clone(),
                                        text("_last_chunk_len"),
                                        Val::Int(0),
                                    ]),
                                )
                                .await?,
                                &world.get(&this, "_SPLIT_THRESHOLD").await?,
                                std::cmp::Ordering::is_ge,
                            )
                            .await?))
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
        })
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin.configured_channels`
fn telegram_topic_routing_mixin_configured_channels(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut group_topics = {
            let first_1 = world
                .call(
                    &world.get(&this, "config.extra").await?,
                    "get",
                    Args::new([text("group_topics")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                list(vec![])
            }
        };
        if world
            .is_instance(&group_topics, &world.name("builtins:dict")?)
            .await?
        {
            group_topics = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world.call(&group_topics, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let cid = part_5;
                    let topics = part_6;
                    all_2.push({
                        let new_7 = NewDict::default();
                        new_7.put(text("chat_id"), cid.clone());
                        new_7.put(text("topics"), topics.clone());
                        new_7.done()
                    });
                }
                all_2
            });
        }
        let rows = op(
            world,
            Op::Add,
            &list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &{
                    let first_11 = world.get(&this, "_dm_topics_config").await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let entry_2 = thing_10;
                    all_8.push(Val::tuple([entry_2.clone(), text("dm")]));
                }
                all_8
            }),
            &list({
                let mut all_12 = Vec::new();
                let mut each_13 = Each::of(world, &group_topics).await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    let entry_2 = thing_14;
                    all_12.push(Val::tuple([entry_2.clone(), text("group")]));
                }
                all_12
            }),
        )
        .await?;
        let found = list(vec![]);
        let mut chat_id = Val::None;
        let mut topic = Val::None;
        let mut tid = Val::None;
        let mut each_15 = Each::of(world, &rows).await?;
        while let Some(thing_16) = each_15.next(world).await? {
            let [part_17, part_18] = unpack(world, &thing_16).await?;
            let entry = part_17;
            let kind = part_18;
            chat_id = if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&entry, "get", Args::new([text("chat_id")]))
                    .await?
            } else {
                Val::None
            };
            let mut each_19 = Each::of(
                world,
                &if !chat_id.is_none() {
                    {
                        let first_21 = world
                            .call(&entry, "get", Args::new([text("topics")]))
                            .await?;
                        if world.is_true(&first_21).await? {
                            first_21
                        } else {
                            list(vec![])
                        }
                    }
                } else {
                    Val::tuple([])
                },
            )
            .await?;
            while let Some(thing_20) = each_19.next(world).await? {
                topic = thing_20;
                if world
                    .is_instance(&topic, &world.name("builtins:dict")?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&topic, "get", Args::new([text("thread_id")]))
                                .await?,
                        )
                        .await?
                {
                    tid = call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &topic, &text("thread_id")).await?]),
                    )
                    .await?;
                    world
                        .call(
                            &found,
                            "append",
                            Args::new([Val::tuple([
                                call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
                                tid.clone(),
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_23 = world
                                            .call(&topic, "get", Args::new([text("name")]))
                                            .await?;
                                        if world.is_true(&first_23).await? {
                                            first_23
                                        } else {
                                            {
                                                let mut shown_22 = String::new();
                                                shown_22 +=
                                                    &shown(world, &chat_id, ' ', "").await?;
                                                shown_22.push_str(" / topic ");
                                                shown_22 += &shown(world, &tid, ' ', "").await?;
                                                Val::from(shown_22)
                                            }
                                        }
                                    }]),
                                )
                                .await?,
                                kind.clone(),
                            ])]),
                        )
                        .await?;
                }
            }
        }
        let match_key = world.closure("plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin.configured_channels.<locals>._match_key", &[], telegram_topic_routing_mixin_configured_channels_match_key, vec![Param { name: "name", kind: "", default: None }], &[]);
        let chats_per_name = NewDict::default().done();
        let mut each_24 = Each::of(world, &found).await?;
        while let Some(thing_25) = each_24.next(world).await? {
            let [part_26, part_27, part_28, part_29] = unpack(world, &thing_25).await?;
            chat_id = part_26;
            let _tid_2 = part_27;
            let name = part_28;
            let _kind_2 = part_29;
            world
                .call(
                    &world
                        .call(
                            &chats_per_name,
                            "setdefault",
                            Args::new([
                                world
                                    .call(&match_key, "__call__", Args::new([name.clone()]))
                                    .await?,
                                call(world, "builtins:set", Args::default()).await?,
                            ]),
                        )
                        .await?,
                    "add",
                    Args::new([chat_id.clone()]),
                )
                .await?;
        }
        Ok(list({
            let mut all_30 = Vec::new();
            let mut each_31 = Each::of(world, &found).await?;
            while let Some(thing_32) = each_31.next(world).await? {
                let [part_33, part_34, part_35, part_36] = unpack(world, &thing_32).await?;
                let chat_id_2 = part_33;
                let tid_2 = part_34;
                let name_2 = part_35;
                let kind_2 = part_36;
                all_30.push({
                    let new_37 = NewDict::default();
                    new_37.put(text("id"), {
                        let mut shown_38 = String::new();
                        shown_38 += &shown(world, &chat_id_2, ' ', "").await?;
                        shown_38.push_str(":");
                        shown_38 += &shown(world, &tid_2, ' ', "").await?;
                        Val::from(shown_38)
                    });
                    new_37.put(text("thread_id"), tid_2.clone());
                    new_37.put(text("type"), kind_2.clone());
                    new_37.put(
                        text("name"),
                        if equal(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([item(
                                    world,
                                    &chats_per_name,
                                    &world
                                        .call(&match_key, "__call__", Args::new([name_2.clone()]))
                                        .await?,
                                )
                                .await?]),
                            )
                            .await?,
                            &Val::Int(1),
                        )
                        .await?
                        {
                            name_2.clone()
                        } else {
                            {
                                let mut shown_39 = String::new();
                                shown_39 += &shown(world, &chat_id_2, ' ', "").await?;
                                shown_39.push_str(" / ");
                                shown_39 += &shown(world, &name_2, ' ', "").await?;
                                Val::from(shown_39)
                            }
                        },
                    );
                    new_37.done()
                });
            }
            all_30
        }))
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin.configured_channels.<locals>._match_key`
fn telegram_topic_routing_mixin_configured_channels_match_key(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        world
            .call(
                &world
                    .call(
                        &world.call(&name, "lstrip", Args::new([text("#")])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await
    })
}

/// `plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._merge_saved_dm_topic_ids`
fn telegram_topic_routing_mixin_merge_saved_dm_topic_ids(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut saved = Val::None;
        let mut done_1 = block(async {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            saved = {
                let first_2 = world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &world
                                            .call(
                                                &world
                                                    .call(
                                                        &load_config_readonly,
                                                        "__call__",
                                                        Args::default(),
                                                    )
                                                    .await?,
                                                "get",
                                                Args::new([
                                                    text("platforms"),
                                                    NewDict::default().done(),
                                                ]),
                                            )
                                            .await?,
                                        "get",
                                        Args::new([text("telegram"), NewDict::default().done()]),
                                    )
                                    .await?,
                                "get",
                                Args::new([text("extra"), NewDict::default().done()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("dm_topics")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    list(vec![])
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.telegram_topic_routing:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] Could not read saved DM topic thread_ids: %s"),
                                world.get(&this, "name").await?,
                                e.clone(),
                            ])
                            .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    saved = list(vec![]);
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
        let ids = {
            let new_4 = NewDict::default();
            let mut each_5 = Each::of(world, &saved).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let chat_2 = thing_6;
                if !(world
                    .is_instance(&chat_2, &world.name("builtins:dict")?)
                    .await?)
                {
                    continue;
                }
                let mut each_7 = Each::of(world, &{
                    let first_9 = world
                        .call(&chat_2, "get", Args::new([text("topics")]))
                        .await?;
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let topic_2 = thing_8;
                    if !(world
                        .is_instance(&topic_2, &world.name("builtins:dict")?)
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(&topic_2, "get", Args::new([text("thread_id")]))
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    new_4.put(
                        Val::tuple([
                            call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .call(&chat_2, "get", Args::new([text("chat_id")]))
                                    .await?]),
                            )
                            .await?,
                            world
                                .call(&topic_2, "get", Args::new([text("name")]))
                                .await?,
                        ]),
                        item(world, &topic_2, &text("thread_id")).await?,
                    );
                }
            }
            new_4.done()
        };
        let mut topic = Val::None;
        let mut saved_id = Val::None;
        let mut each_10 = Each::of(world, &{
            let first_12 = world.get(&this, "_dm_topics_config").await?;
            if world.is_true(&first_12).await? {
                first_12
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let chat = thing_11;
            let mut each_13 = Each::of(world, &{
                let first_15 = world
                    .call(&chat, "get", Args::new([text("topics")]))
                    .await?;
                if world.is_true(&first_15).await? {
                    first_15
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                topic = thing_14;
                if world
                    .is_true(&{
                        saved_id = world
                            .call(
                                &ids,
                                "get",
                                Args::new([Val::tuple([
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([world
                                            .call(&chat, "get", Args::new([text("chat_id")]))
                                            .await?]),
                                    )
                                    .await?,
                                    world.call(&topic, "get", Args::new([text("name")])).await?,
                                ])]),
                            )
                            .await?;
                        saved_id.clone()
                    })
                    .await?
                {
                    put_item(world, &topic, &text("thread_id"), saved_id.clone()).await?;
                }
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._admit_topic_follow",
        telegram_topic_routing_mixin_admit_topic_follow
    ),
    code!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._decide_topic_follow",
        telegram_topic_routing_mixin_decide_topic_follow
    ),
    code!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._topic_gates_pass",
        telegram_topic_routing_mixin_topic_gates_pass
    ),
    code!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._log_topic_gate_drop",
        telegram_topic_routing_mixin_log_topic_gate_drop
    ),
    code!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._is_ignored_root_dm",
        telegram_topic_routing_mixin_is_ignored_root_dm
    ),
    code!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._root_lobby_key",
        telegram_topic_routing_mixin_root_lobby_key
    ),
    code!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._continues_lobby_split",
        telegram_topic_routing_mixin_continues_lobby_split
    ),
    code!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin.configured_channels",
        telegram_topic_routing_mixin_configured_channels
    ),
    code!(
        "plugins.platforms.telegram.telegram_topic_routing:TelegramTopicRoutingMixin._merge_saved_dm_topic_ids",
        telegram_topic_routing_mixin_merge_saved_dm_topic_ids
    ),
];
