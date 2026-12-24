//! `cron.bot_chat_legacy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.bot_chat_legacy:defer`
fn defer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let job = locals.take("job");
        let content = locals.take("content");
        let home = locals.take("home");
        let for_failure = locals.take("for_failure");
        let time = world.look_up("time").await?;
        let root = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(
                        &call(
                            world,
                            "cron.bot_chat_legacy:get_hermes_home",
                            Args::default(),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &text("cron"),
            )
            .await?,
            &text("bot_chat_pending"),
        )
        .await?;
        call(
            world,
            "cron.bot_chat_legacy:make_user_dir",
            Args::new([root.clone()])
                .with("parents", Val::Bool(true))
                .with("exist_ok", Val::Bool(true))
                .with("mode", Val::Int(448)),
        )
        .await?;
        let path = op(world, Op::Div, &root, &{
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &key, ' ', "").await?;
            shown_1.push_str(".json");
            Val::from(shown_1)
        })
        .await?;
        if !(world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?)
        {
            call(
                world,
                "cron.bot_chat_legacy:atomic_json_write",
                Args::new([
                    path.clone(),
                    call(
                        world,
                        "builtins:dict",
                        Args::default()
                            .with("id", key.clone())
                            .with("status", text("queued"))
                            .with("job", {
                                let new_2 = NewDict::default();
                                let mut each_3 = Each::of(
                                    world,
                                    &Val::tuple([text("id"), text("name"), text("execution_id")]),
                                )
                                .await?;
                                while let Some(thing_4) = each_3.next(world).await? {
                                    let k = thing_4;
                                    if !(contains(world, &job, &k).await?) {
                                        continue;
                                    }
                                    new_2.put(k.clone(), item(world, &job, &k).await?);
                                }
                                new_2.done()
                            })
                            .with("content", content.clone())
                            .with(
                                "home",
                                call(world, "builtins:str", Args::new([home.clone()])).await?,
                            )
                            .with("for_failure", for_failure.clone())
                            .with(
                                "sequence",
                                world.call(&time, "time_ns", Args::default()).await?,
                            ),
                    )
                    .await?,
                ])
                .with("fsync_dir", Val::Bool(true))
                .with("mode", Val::Int(384)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.bot_chat_legacy:parked_outcome`
fn parked_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let root = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(
                        &call(
                            world,
                            "cron.bot_chat_legacy:get_hermes_home",
                            Args::default(),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &text("cron"),
            )
            .await?,
            &text("bot_chat_pending"),
        )
        .await?;
        let mut failure = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "cron.bot_chat_legacy:_records",
                Args::new([
                    root.clone(),
                    Val::tuple([
                        text("queued"),
                        text("failed"),
                        text("ambiguous"),
                        text("claimed"),
                    ]),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let _unused = part_3;
            let record = part_4;
            let job = world.call(&record, "get", Args::new([text("job")])).await?;
            if world
                .is_instance(&job, &world.name("builtins:dict")?)
                .await?
                && (equal(
                    world,
                    &world
                        .call(&job, "get", Args::new([text("execution_id")]))
                        .await?,
                    &execution_id,
                )
                .await?)
            {
                if equal(
                    world,
                    &item(world, &record, &text("status")).await?,
                    &text("queued"),
                )
                .await?
                {
                    return Ok(Val::tuple([text("queued"), Val::None]));
                }
                failure = Val::tuple([
                    text("failed"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_5 = world
                                .call(&record, "get", Args::new([text("error")]))
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("Bot Chat delivery failed")
                            }
                        }]),
                    )
                    .await?,
                ]);
            }
        }
        Ok(failure.clone())
    })
}

/// `cron.bot_chat_legacy:deferrable_failure`
fn deferrable_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let gatewayrpcerror = world
            .look_up("hermes_cli.gateway_client:GatewayRPCError")
            .await?;
        let owner_state_refusals = world
            .look_up("bots.failure_reasons:OWNER_STATE_REFUSALS")
            .await?;
        let predialerror = world.look_up("bots.live_delivery:PreDialError").await?;
        if world.is_instance(&exc, &predialerror).await? {
            return Ok(text("target authority unreachable before the send"));
        }
        if world.is_instance(&exc, &gatewayrpcerror).await?
            && (contains(
                world,
                &owner_state_refusals,
                &call(world, "builtins:str", Args::new([exc.clone()])).await?,
            )
            .await?)
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("target owner busy (");
                shown_1 += &shown(world, &exc, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            });
        }
        Ok(Val::None)
    })
}

/// `cron.bot_chat_legacy:drain_legacy_pending`
fn drain_legacy_pending(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(
                        &call(
                            world,
                            "cron.bot_chat_legacy:get_hermes_home",
                            Args::default(),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &text("cron"),
            )
            .await?,
            &text("bot_chat_pending"),
        )
        .await?;
        if !(world
            .is_true(&world.call(&root, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "cron.bot_chat_legacy:_records",
                Args::new([root.clone(), Val::tuple([text("queued")])]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let path = part_3;
            let record = part_4;
            let mut done_5 = block(async {
                if (ordered(
                    world,
                    &world
                        .call(&record, "get", Args::new([text("retry_at"), Val::Int(0)]))
                        .await?,
                    &call(world, "cron.bot_chat_legacy:_now", Args::default()).await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                    || !(world
                        .is_true(
                            &call(
                                world,
                                "cron.bot_chat_legacy:_dispose",
                                Args::new([path.clone(), record.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    return Ok(Flow::Continue);
                }
                call(
                    world,
                    "cron.bot_chat_legacy:atomic_json_write",
                    Args::new([path.clone(), record.clone()])
                        .with("fsync_dir", Val::Bool(true))
                        .with("mode", Val::Int(384)),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_6.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("cron.bot_chat_legacy:logger").await?,
                                "log",
                                Args::new([
                                    if contains(
                                        world,
                                        &world.look_up("cron.bot_chat_legacy:_warned").await?,
                                        &path,
                                    )
                                    .await?
                                    {
                                        world.look_up("logging:DEBUG").await?
                                    } else {
                                        world.look_up("logging:WARNING").await?
                                    },
                                    text("Legacy Bot Chat pending record %s left queued: %s"),
                                    path.clone(),
                                    exc.clone(),
                                ])
                                .with("exc_info", error_6.clone()),
                            )
                            .await?;
                        world
                            .call(
                                &world.look_up("cron.bot_chat_legacy:_warned").await?,
                                "add",
                                Args::new([path.clone()]),
                            )
                            .await?;
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if equal(
                world,
                &item(world, &record, &text("status")).await?,
                &text("queued"),
            )
            .await?
            {
                continue;
            }
            world
                .call(
                    &world.look_up("cron.bot_chat_legacy:logger").await?,
                    "info",
                    Args::new([
                        text("Legacy Bot Chat pending record %s -> %s"),
                        world.get(&path, "name").await?,
                        item(world, &record, &text("status")).await?,
                    ]),
                )
                .await?;
            let job = {
                let first_7 = world.call(&record, "get", Args::new([text("job")])).await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    NewDict::default().done()
                }
            };
            if (contains(
                world,
                &Val::tuple([text("transferred"), text("suppressed"), text("failed")]),
                &item(world, &record, &text("status")).await?,
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(&job, "get", Args::new([text("execution_id")]))
                            .await?,
                    )
                    .await?
            {
                call(
                    world,
                    "cron.bot_chat_legacy:_settle_parked",
                    Args::new([record.clone(), job.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.bot_chat_legacy:defer", defer),
    code!("cron.bot_chat_legacy:parked_outcome", parked_outcome),
    code!(
        "cron.bot_chat_legacy:deferrable_failure",
        deferrable_failure
    ),
    code!(
        "cron.bot_chat_legacy:drain_legacy_pending",
        drain_legacy_pending
    ),
];
