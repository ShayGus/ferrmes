//! `plugins.platforms.telegram.telegram_flood_cooldown` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_flood_cooldown:_bot_id`
fn bot_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let head = item(
            world,
            &world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([adapter.clone(), text("config"), Val::None]),
                                    )
                                    .await?,
                                    text("token"),
                                    Val::None,
                                ]),
                            )
                            .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "split",
                    Args::new([text(":"), Val::Int(1)]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        Ok(
            if world
                .is_true(&world.call(&head, "isdigit", Args::default()).await?)
                .await?
            {
                head.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `plugins.platforms.telegram.telegram_flood_cooldown:_windows`
fn windows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let until = world
            .call(
                &world.get(&adapter, "__dict__").await?,
                "setdefault",
                Args::new([
                    text("_telegram_send_cooldown_until"),
                    NewDict::default().done(),
                ]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&adapter, "__dict__").await?,
                        "setdefault",
                        Args::new([text("_telegram_send_cooldown_loaded"), Val::Bool(false)]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(until.clone());
        }
        world
            .set(&adapter, "_telegram_send_cooldown_loaded", Val::Bool(true))
            .await?;
        let path = call(
            world,
            "plugins.platforms.telegram.telegram_flood_cooldown:_store_path",
            Args::new([adapter.clone()]),
        )
        .await?;
        if path.is_none() {
            return Ok(until.clone());
        }
        let mut saved = Val::None;
        let mut done_1 = block(async {
            saved = {
                let first_2 = world
                    .call(
                        &call(
                            world,
                            "json:loads",
                            Args::new([world
                                .call(
                                    &path,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?]),
                        )
                        .await?,
                        "get",
                        Args::new([text("until")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(until.clone()));
                })
                .await;
            } else if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up(
                                    "plugins.platforms.telegram.telegram_flood_cooldown:logger",
                                )
                                .await?,
                            "warning",
                            Args::new([
                                text("[Telegram] Ignoring unreadable flood windows at %s"),
                                path.clone(),
                            ])
                            .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(until.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                call(world, "time:time", Args::default()).await?,
                world
                    .call(
                        &call(world, "asyncio:get_running_loop", Args::default()).await?,
                        "time",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        let now = part_4;
        let loop_now = part_5;
        let mut each_6 = Each::of(
            world,
            &if world
                .is_instance(&saved, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&saved, "items", Args::default()).await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let chat = part_8;
            let deadline = part_9;
            if !(world
                .is_instance(
                    &deadline,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?)
                || (ordered(world, &deadline, &now, std::cmp::Ordering::is_le).await?)
            {
                continue;
            }
            let resumed = op(world, Op::Add, &loop_now, &call(world, "builtins:min", Args::new([op(world, Op::Sub, &call(world, "builtins:float", Args::new([deadline.clone()])).await?, &now).await?, world.look_up("plugins.platforms.telegram.telegram_flood_cooldown:_MAX_WINDOW_SECONDS").await?])).await?).await?;
            let new_10 = call(
                world,
                "builtins:max",
                Args::new([
                    world
                        .call(
                            &until,
                            "get",
                            Args::new([
                                call(world, "builtins:str", Args::new([chat.clone()])).await?,
                                Val::Float(0.0),
                            ]),
                        )
                        .await?,
                    resumed.clone(),
                ]),
            )
            .await?;
            put_item(
                world,
                &until,
                &call(world, "builtins:str", Args::new([chat.clone()])).await?,
                new_10,
            )
            .await?;
            world.call(&world.look_up("plugins.platforms.telegram.telegram_flood_cooldown:logger").await?, "warning", Args::new([text("[Telegram] Flood window for chat %s carried over from the previous run (%.0fs left)"), chat.clone(), op(world, Op::Sub, &resumed, &loop_now).await?])).await?;
        }
        Ok(until.clone())
    })
}

/// `plugins.platforms.telegram.telegram_flood_cooldown:_schedule_persist`
fn schedule_persist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let path = Shared::of(
            call(
                world,
                "plugins.platforms.telegram.telegram_flood_cooldown:_store_path",
                Args::new([adapter.get()]),
            )
            .await?,
        );
        if path.get().is_none() {
            return Ok(Val::None);
        }
        let new_1 = Val::Bool(true);
        world
            .set(&adapter.get(), "_telegram_send_cooldown_dirty", new_1)
            .await?;
        let task = world
            .call(
                &world.get(&adapter.get(), "__dict__").await?,
                "get",
                Args::new([text("_telegram_send_cooldown_flush")]),
            )
            .await?;
        if !task.is_none()
            && !(world
                .is_true(&world.call(&task, "done", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let flush = world.closure(
            "plugins.platforms.telegram.telegram_flood_cooldown:_schedule_persist.<locals>._flush",
            &["async"],
            schedule_persist_flush,
            vec![],
            &[("adapter", &adapter), ("path", &path)],
        );
        let new_2 = world
            .call(
                &call(world, "asyncio:get_running_loop", Args::default()).await?,
                "create_task",
                Args::new([world.call(&flush, "__call__", Args::default()).await?])
                    .with("name", text("telegram-flood-window-persist")),
            )
            .await?;
        world
            .set(&adapter.get(), "_telegram_send_cooldown_flush", new_2)
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_flood_cooldown:_schedule_persist.<locals>._flush`
fn schedule_persist_flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let path = locals.shared("path");
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        let atomic_json_write = world.look_up("utils:atomic_json_write").await?;
        while world
            .is_true(
                &world
                    .get(&adapter.get(), "_telegram_send_cooldown_dirty")
                    .await?,
            )
            .await?
        {
            let new_1 = Val::Bool(false);
            world
                .set(&adapter.get(), "_telegram_send_cooldown_dirty", new_1)
                .await?;
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(
                            &call(world, "asyncio:get_running_loop", Args::default()).await?,
                            "time",
                            Args::default(),
                        )
                        .await?,
                    call(world, "time:time", Args::default()).await?,
                ]),
            )
            .await?;
            let loop_now = part_2;
            let now = part_3;
            let snapshot = {
                let new_4 = NewDict::default();
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .get(&adapter.get(), "_telegram_send_cooldown_until")
                                .await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let chat = part_7;
                    let deadline = part_8;
                    if !(ordered(world, &deadline, &loop_now, std::cmp::Ordering::is_gt).await?) {
                        continue;
                    }
                    new_4.put(
                        chat.clone(),
                        op(
                            world,
                            Op::Add,
                            &now,
                            &op(world, Op::Sub, &deadline, &loop_now).await?,
                        )
                        .await?,
                    );
                }
                new_4.done()
            };
            let mut done_9 = block(async {
                world
                    .call(
                        &mkdir_under_hermes_home,
                        "__call__",
                        Args::new([world.get(&path.get(), "parent").await?]),
                    )
                    .await?;
                world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([atomic_json_write.clone(), path.get(), {
                                let new_10 = NewDict::default();
                                new_10.put(text("until"), snapshot.clone());
                                new_10.done()
                            }])
                            .with("indent", Val::None),
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_9 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                    done_9 = block(async {
                        world
                            .call(
                                &world
                                    .look_up(
                                        "plugins.platforms.telegram.telegram_flood_cooldown:logger",
                                    )
                                    .await?,
                                "warning",
                                Args::new([
                                    text("[Telegram] Failed to persist flood windows to %s"),
                                    path.get(),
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

/// `plugins.platforms.telegram.telegram_flood_cooldown:TelegramFloodCooldownMixin._record_send_flood_cooldown`
fn telegram_flood_cooldown_mixin_record_send_flood_cooldown(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let wait = locals.take("wait");
        let flood_cap_result = world
            .look_up("plugins.platforms.telegram.adapter:_flood_cap_result")
            .await?;
        let until = call(
            world,
            "plugins.platforms.telegram.telegram_flood_cooldown:_windows",
            Args::new([this.clone()]),
        )
        .await?;
        let new_1 = op(world, Op::Add, &world.call(&call(world, "asyncio:get_running_loop", Args::default()).await?, "time", Args::default()).await?, &call(world, "builtins:max", Args::new([Val::Float(1.0), call(world, "builtins:min", Args::new([call(world, "builtins:float", Args::new([wait.clone()])).await?, world.look_up("plugins.platforms.telegram.telegram_flood_cooldown:_MAX_WINDOW_SECONDS").await?])).await?])).await?).await?;
        put_item(
            world,
            &until,
            &call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "plugins.platforms.telegram.telegram_flood_cooldown:normalize_telegram_chat_id",
                    Args::new([chat_id.clone()]),
                )
                .await?]),
            )
            .await?,
            new_1,
        )
        .await?;
        call(
            world,
            "plugins.platforms.telegram.telegram_flood_cooldown:_schedule_persist",
            Args::new([this.clone()]),
        )
        .await?;
        world
            .call(&flood_cap_result, "__call__", Args::new([wait.clone()]))
            .await
    })
}

/// `plugins.platforms.telegram.telegram_flood_cooldown:TelegramFloodCooldownMixin._send_flood_cooldown_remaining`
fn telegram_flood_cooldown_mixin_send_flood_cooldown_remaining(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let until = call(
            world,
            "plugins.platforms.telegram.telegram_flood_cooldown:_windows",
            Args::new([this.clone()]),
        )
        .await?;
        let key = call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "plugins.platforms.telegram.telegram_flood_cooldown:normalize_telegram_chat_id",
                Args::new([chat_id.clone()]),
            )
            .await?]),
        )
        .await?;
        let deadline = world.call(&until, "get", Args::new([key.clone()])).await?;
        if deadline.is_none() {
            return Ok(Val::None);
        }
        let remaining = op(
            world,
            Op::Sub,
            &deadline,
            &world
                .call(
                    &call(world, "asyncio:get_running_loop", Args::default()).await?,
                    "time",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            return Ok(remaining.clone());
        }
        world
            .call(&until, "pop", Args::new([key.clone(), Val::None]))
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_flood_cooldown:_bot_id",
        bot_id
    ),
    code!(
        "plugins.platforms.telegram.telegram_flood_cooldown:_windows",
        windows
    ),
    code!(
        "plugins.platforms.telegram.telegram_flood_cooldown:_schedule_persist",
        schedule_persist
    ),
    code!(
        "plugins.platforms.telegram.telegram_flood_cooldown:TelegramFloodCooldownMixin._record_send_flood_cooldown",
        telegram_flood_cooldown_mixin_record_send_flood_cooldown
    ),
    code!(
        "plugins.platforms.telegram.telegram_flood_cooldown:TelegramFloodCooldownMixin._send_flood_cooldown_remaining",
        telegram_flood_cooldown_mixin_send_flood_cooldown_remaining
    ),
];
