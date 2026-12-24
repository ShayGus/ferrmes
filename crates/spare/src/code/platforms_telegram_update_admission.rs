//! `plugins.platforms.telegram.update_admission` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.update_admission:_field_names`
fn field_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let update = locals.take("update");
        let names = world.closure(
            "plugins.platforms.telegram.update_admission:_field_names.<locals>.names",
            &[],
            field_names_names,
            vec![Param {
                name: "data",
                kind: "",
                default: None,
            }],
            &[],
        );
        let data = world.call(&update, "to_dict", Args::default()).await?;
        world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(&names, "__call__", Args::new([data.clone()]))
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let name = thing_3;
                        all_1.push(
                            if world
                                .is_instance(
                                    &item(world, &data, &name).await?,
                                    &world.name("builtins:dict")?,
                                )
                                .await?
                            {
                                {
                                    let mut shown_4 = String::new();
                                    shown_4 += &shown(world, &name, ' ', "").await?;
                                    shown_4.push_str("(");
                                    shown_4 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &text(","),
                                                "join",
                                                Args::new([world
                                                    .call(
                                                        &names,
                                                        "__call__",
                                                        Args::new([
                                                            item(world, &data, &name).await?
                                                        ]),
                                                    )
                                                    .await?]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_4.push_str(")");
                                    Val::from(shown_4)
                                }
                            } else {
                                name.clone()
                            },
                        );
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `plugins.platforms.telegram.update_admission:_field_names.<locals>.names`
fn field_names_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "builtins:sorted",
                    Args::new([world.call(&data, "items", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let value = part_5;
                if !(!matches!(value.clone(), Val::Bool(false))) {
                    continue;
                }
                all_1.push(name.clone());
            }
            all_1
        }))
    })
}

/// `plugins.platforms.telegram.update_admission:_flush_receipts`
fn flush_receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        while world
            .is_true(&world.get(&adapter, "_update_receipts_dirty").await?)
            .await?
        {
            let bot_id = world
                .call(
                    &world.get(&adapter, "_update_receipts_dirty").await?,
                    "pop",
                    Args::default(),
                )
                .await?;
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    {
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &bot_id, ' ', "").await?;
                        shown_1.push_str(":");
                        Val::from(shown_1)
                    },
                    op(
                        world,
                        Op::Sub,
                        &call(world, "time:time", Args::default()).await?,
                        &world
                            .look_up(
                                "plugins.platforms.telegram.update_admission:RECEIPT_TTL_SECONDS",
                            )
                            .await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            let prefix = part_2;
            let cutoff = part_3;
            let ids = {
                let new_4 = NewDict::default();
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&adapter, "_seen_update_ids").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let key = part_7;
                    let ts = part_8;
                    if !(world
                        .is_true(
                            &world
                                .call(&key, "startswith", Args::new([prefix.clone()]))
                                .await?,
                        )
                        .await?
                        && world
                            .is_instance(&ts, &world.name("builtins:float")?)
                            .await?
                        && (ordered(world, &ts, &cutoff, std::cmp::Ordering::is_gt).await?))
                    {
                        continue;
                    }
                    new_4.put(
                        item(
                            world,
                            &key,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        ts.clone(),
                    );
                }
                new_4.done()
            };
            let path = call(
                world,
                "plugins.platforms.telegram.update_admission:_receipt_path",
                Args::new([adapter.clone(), bot_id.clone()]),
            )
            .await?;
            let mut done_9 = block(async {
world.call(&mkdir_under_hermes_home, "__call__", Args::new([world.get(&path, "parent").await?])).await?;
world.wait(call(world, "asyncio:to_thread", Args::new([world.look_up("plugins.platforms.telegram.update_admission:atomic_json_write").await?, path.clone(), { let new_10 = NewDict::default();
new_10.put(text("update_ids"), ids.clone());
new_10.done() }]).with("indent", Val::None)).await?).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_11) = &done_9 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                    done_9 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.telegram.update_admission:logger")
                                    .await?,
                                "warning",
                                Args::new([
                                    text("[Telegram] Failed to persist update receipts to %s"),
                                    path.clone(),
                                ])
                                .with("exc_info", error_11.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.update_admission:PerChatUpdateProcessor._lane_keys`
fn per_chat_update_processor_lane_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat = locals.take("chat");
        let message = locals.take("message");
        let lane = call(
            world,
            "plugins.platforms.telegram.update_admission:_topic_lane",
            Args::new([message.clone()]),
        )
        .await?;
        let adopted = if (!world.get(&this, "_adopt").await?.is_none()) && !message.is_none() {
            world
                .call(&this, "_adopt", Args::new([message.clone()]))
                .await?
        } else {
            Val::None
        };
        if !adopted.is_none() {
            return Ok(Val::tuple([
                Val::tuple([world.get(&chat, "id").await?, Val::None]),
                Val::tuple([world.get(&chat, "id").await?, adopted.clone()]),
            ]));
        }
        Ok(Val::tuple([Val::tuple([
            world.get(&chat, "id").await?,
            if lane.is_none() {
                Val::None
            } else {
                call(world, "builtins:str", Args::new([lane.clone()])).await?
            },
        ])]))
    })
}

/// `plugins.platforms.telegram.update_admission:PerChatUpdateProcessor.do_process_update`
fn per_chat_update_processor_do_process_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let update = locals.take("update");
        let coroutine = locals.take("coroutine");
        let chat = call(
            world,
            "builtins:getattr",
            Args::new([update.clone(), text("effective_chat"), Val::None]),
        )
        .await?;
        if chat.is_none() {
            world.wait(coroutine.clone()).await?;
            return Ok(Val::None);
        }
        let keys = Shared::of(
            world
                .call(
                    &this.get(),
                    "_lane_keys",
                    Args::new([
                        chat.clone(),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([update.clone(), text("effective_message"), Val::None]),
                        )
                        .await?,
                    ]),
                )
                .await?,
        );
        let prevs = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &keys.get()).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let key_2 = thing_6;
                            all_4.push(
                                world
                                    .call(
                                        &world.get(&this.get(), "_tails").await?,
                                        "get",
                                        Args::new([key_2.clone()]),
                                    )
                                    .await?,
                            );
                        }
                        all_4
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let prev_2 = thing_3;
                if !!prev_2.is_none() {
                    continue;
                }
                all_1.push(prev_2.clone());
            }
            all_1
        });
        let done = Shared::of(
            world
                .call(
                    &call(world, "asyncio:get_running_loop", Args::default()).await?,
                    "create_future",
                    Args::default(),
                )
                .await?,
        );
        let mut each_7 = Each::of(world, &keys.get()).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let key = thing_8;
            let new_9 = done.get();
            put_item(world, &world.get(&this.get(), "_tails").await?, &key, new_9).await?;
        }
        let mut prev = Val::None;
        let done_10 = block(async {
            let mut each_11 = Each::of(world, &prevs).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                prev = thing_12;
                let mut done_13 = block(async {
                    world
                        .wait(call(world, "asyncio:shield", Args::new([prev.clone()])).await?)
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_14) = &done_13 {
                    let error_14 = error_14.clone();
                    if takes(world, &error_14, &world.name("builtins:BaseException")?).await? {
                        done_13 = block(async {
                            if world
                                .is_true(
                                    &call(
                                        world,
                                        "asyncio:iscoroutine",
                                        Args::new([coroutine.clone()]),
                                    )
                                    .await?,
                                )
                                .await?
                            {
                                world.call(&coroutine, "close", Args::default()).await?;
                            }
                            return Err(error_14.clone());
                        })
                        .await;
                    }
                }
                match done_13? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            world.wait(coroutine.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_15 = block(async {
let waiting = Shared::of(list({ let mut all_16 = Vec::new();
let mut each_17 = Each::of(world, &prevs).await?;
while let Some(thing_18) = each_17.next(world).await? {
let prev_2 = thing_18;
if !(!(world.is_true(&world.call(&prev_2, "done", Args::default()).await?).await?)) { continue; }
all_16.push(prev_2.clone());
}
all_16 }));
let release = world.closure("plugins.platforms.telegram.update_admission:PerChatUpdateProcessor.do_process_update.<locals>.release", &[], per_chat_update_processor_do_process_update_release, vec![Param { name: "_prev", kind: "", default: Some(Val::None) }], &[("done", &done), ("keys", &keys), ("self", &this), ("waiting", &waiting)]);
if !world.is_true(&waiting.get()).await? {
world.call(&release, "__call__", Args::default()).await?;
}
let mut each_19 = Each::of(world, &waiting.get()).await?;
while let Some(thing_20) = each_19.next(world).await? {
prev = thing_20;
world.call(&prev, "add_done_callback", Args::new([release.clone()])).await?;
}
Ok(Flow::Next)
}).await?;
        match end_15 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.update_admission:PerChatUpdateProcessor.do_process_update.<locals>.release`
fn per_chat_update_processor_do_process_update_release(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let done = locals.shared("done");
        let keys = locals.shared("keys");
        let this = locals.shared("self");
        let waiting = locals.shared("waiting");
        if world
            .is_true(&world.call(&done.get(), "done", Args::default()).await?)
            .await?
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &waiting.get()).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let prev = thing_4;
                    if (!(world
                        .is_true(&world.call(&prev, "done", Args::default()).await?)
                        .await?))
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Ok(Val::None);
        }
        world
            .call(&done.get(), "set_result", Args::new([Val::None]))
            .await?;
        let mut each_5 = Each::of(world, &keys.get()).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let key = thing_6;
            if is_same(
                &world
                    .call(
                        &world.get(&this.get(), "_tails").await?,
                        "get",
                        Args::new([key.clone()]),
                    )
                    .await?,
                &done.get(),
            ) {
                remove_item(world, &world.get(&this.get(), "_tails").await?, &key).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.update_admission:build_update_processor`
fn build_update_processor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let name = world.get(&adapter, "name").await?;
        let raw = world.call(&world.get(&adapter, "config.extra").await?, "get", Args::new([text("max_concurrent_updates"), world.look_up("plugins.platforms.telegram.update_admission:DEFAULT_MAX_CONCURRENT_UPDATES").await?])).await?;
        let mut limit = call(
            world,
            "plugins.platforms.telegram.update_admission:coerce_port",
            Args::new([raw.clone(), Val::Int(0)]),
        )
        .await?;
        if ordered(world, &limit, &Val::Int(1), std::cmp::Ordering::is_lt).await? {
            world.call(&world.look_up("plugins.platforms.telegram.update_admission:logger").await?, "warning", Args::new([text("[%s] Invalid max_concurrent_updates=%r; using %d"), name.clone(), raw.clone(), world.look_up("plugins.platforms.telegram.update_admission:DEFAULT_MAX_CONCURRENT_UPDATES").await?])).await?;
            limit = world
                .look_up(
                    "plugins.platforms.telegram.update_admission:DEFAULT_MAX_CONCURRENT_UPDATES",
                )
                .await?;
        }
        call(
            world,
            "plugins.platforms.telegram.update_admission:PerChatUpdateProcessor",
            Args::new([limit.clone()])
                .with("adopt", world.get(&adapter, "_admit_topic_follow").await?),
        )
        .await
    })
}

/// `plugins.platforms.telegram.update_admission:TelegramApplication.process_update`
fn telegram_application_process_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let update = locals.take("update");
        if !(world
            .is_instance(
                &update,
                &world
                    .look_up("plugins.platforms.telegram.update_admission:Update")
                    .await?,
            )
            .await?)
        {
            return world.wait(world.call(&call(world, "builtins:super", Args::new([world.class_value("plugins.platforms.telegram.update_admission:TelegramApplication"), this.clone()])).await?, "process_update", Args::new([update.clone()])).await?).await;
        }
        let bot_id = world.get(&this, "bot.id").await?;
        let key = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &bot_id, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &world.get(&update, "update_id").await?, ' ', "").await?;
            Val::from(shown_1)
        };
        call(
            world,
            "plugins.platforms.telegram.update_admission:_load_receipts",
            Args::new([world.get(&this, "adapter").await?, bot_id.clone()]),
        )
        .await?;
        let own_2 = world.get(&this, "adapter").await?;
        let new = change(
            world,
            Op::Add,
            &world.get(&own_2, "_updates_dispatched_total").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_2, "_updates_dispatched_total", new).await?;
        let seen = world.get(&this, "adapter._seen_update_ids").await?;
        let pending = world.get(&this, "adapter._inflight_update_ids").await?;
        if (contains(world, &seen, &key).await?) || (contains(world, &pending, &key).await?) {
            return Ok(Val::None);
        }
        let claim = call(
            world,
            "plugins.platforms.telegram.update_admission:_Claim",
            Args::new([
                key.clone(),
                call(world, "asyncio:current_task", Args::default()).await?,
                update.clone(),
            ]),
        )
        .await?;
        put_item(world, &pending, &key, claim.clone()).await?;
        let token = world
            .call(
                &world.get(&this, "_current_claim").await?,
                "set",
                Args::new([claim.clone()]),
            )
            .await?;
        let mut done_3 = block(async {
world.wait(world.call(&call(world, "builtins:super", Args::new([world.class_value("plugins.platforms.telegram.update_admission:TelegramApplication"), this.clone()])).await?, "process_update", Args::new([update.clone()])).await?).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:BaseException")?).await? {
                done_3 = block(async {
                    world.set(&claim, "failed", Val::Bool(true)).await?;
                    return Err(error_4.clone());
                })
                .await;
            }
        }
        let end_5 = block(async {
            world
                .call(
                    &world.get(&this, "_current_claim").await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            world
                .call(&this, "_release_claim", Args::new([claim.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.update_admission:_field_names",
        field_names
    ),
    code!(
        "plugins.platforms.telegram.update_admission:_flush_receipts",
        flush_receipts
    ),
    code!(
        "plugins.platforms.telegram.update_admission:PerChatUpdateProcessor._lane_keys",
        per_chat_update_processor_lane_keys
    ),
    code!(
        "plugins.platforms.telegram.update_admission:PerChatUpdateProcessor.do_process_update",
        per_chat_update_processor_do_process_update
    ),
    code!(
        "plugins.platforms.telegram.update_admission:build_update_processor",
        build_update_processor
    ),
    code!(
        "plugins.platforms.telegram.update_admission:TelegramApplication.process_update",
        telegram_application_process_update
    ),
];
