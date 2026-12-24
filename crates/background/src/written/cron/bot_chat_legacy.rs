//! `cron.bot_chat_legacy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.bot_chat_legacy:_records`
fn records(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let statuses = locals.take("statuses");
        let found = list(vec![]);
        let mut record = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&root, "glob", Args::new([text("*.json")]))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let mut done_3 = block(async {
                record = call(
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
                .await?;
                if !(world
                    .is_instance(&record, &world.name("builtins:dict")?)
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("expected a JSON object, got ");
                                shown_4 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(
                                                world,
                                                "builtins:type",
                                                Args::new([record.clone()]),
                                            )
                                            .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    exc = Val::from(error_5.clone());
                    done_3 = block(async {
if !contains(world, &world.look_up("cron.bot_chat_legacy:_warned").await?, &path).await? {
world.call(&world.look_up("cron.bot_chat_legacy:_warned").await?, "add", Args::new([path.clone()])).await?;
world.call(&world.look_up("cron.bot_chat_legacy:logger").await?, "error", Args::new([text("Unreadable legacy Bot Chat pending record %s kept as evidence: %s"), path.clone(), exc.clone()])).await?;
}
return Ok(Flow::Continue);
}).await;
                }
            }
            match done_3? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if contains(
                world,
                &statuses,
                &world
                    .call(&record, "get", Args::new([text("status")]))
                    .await?,
            )
            .await?
            {
                world
                    .call(
                        &found,
                        "append",
                        Args::new([Val::tuple([path.clone(), record.clone()])]),
                    )
                    .await?;
            }
        }
        call(
            world,
            "builtins:sorted",
            Args::new([found.clone()]).with(
                "key",
                world.closure(
                    "cron.bot_chat_legacy:_records.<locals>.<lambda>",
                    &[],
                    records_lambda,
                    vec![Param {
                        name: "item",
                        kind: "",
                        default: None,
                    }],
                    &[],
                ),
            ),
        )
        .await
    })
}

/// `cron.bot_chat_legacy:_records.<locals>.<lambda>`
fn records_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        Ok(Val::tuple([
            world
                .call(
                    &item(world, &item_, &Val::Int(1)).await?,
                    "get",
                    Args::new([text("sequence"), Val::Int(0)]),
                )
                .await?,
            world
                .get(&item(world, &item_, &Val::Int(0)).await?, "name")
                .await?,
        ]))
    })
}

/// `cron.bot_chat_legacy:_retry`
fn retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let exc = locals.take("exc");
        let gatewayrpcerror = world
            .look_up("hermes_cli.gateway_client:GatewayRPCError")
            .await?;
        if world.is_instance(&exc, &gatewayrpcerror).await?
            && (!matches!(
                world
                    .call(
                        &world.get(&exc, "data").await?,
                        "get",
                        Args::new([text("admitted")])
                    )
                    .await?,
                Val::Bool(true)
            ))
        {
            let mut reason = call(world, "builtins:str", Args::new([exc.clone()])).await?;
            if (contains(
                world,
                &Val::tuple([text("admission_conflict"), text("not_found")]),
                &reason,
            )
            .await?)
                && (equal(
                    world,
                    &world
                        .call(
                            &world.get(&exc, "data").await?,
                            "get",
                            Args::new([text("field")]),
                        )
                        .await?,
                    &text("session_id"),
                )
                .await?)
            {
                reason = world
                    .call(
                        &world.get(&exc, "data").await?,
                        "get",
                        Args::new([text("detail")]),
                    )
                    .await?;
            }
            if contains(
                world,
                &Val::tuple([
                    text("permission_denied"),
                    text("invalid_params"),
                    text("profile_mismatch"),
                    text("session_missing"),
                    text("session_reset"),
                    text("session_ended"),
                ]),
                &reason,
            )
            .await?
            {
                put_item(
                    world,
                    &record,
                    &text("refusals"),
                    op(
                        world,
                        Op::Add,
                        &world
                            .call(&record, "get", Args::new([text("refusals"), Val::Int(0)]))
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?;
                if ordered(
                    world,
                    &item(world, &record, &text("refusals")).await?,
                    &Val::Int(3),
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    world
                        .call(
                            &record,
                            "update",
                            Args::default()
                                .with("status", text("failed"))
                                .with("error", {
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("Bot Chat delivery refused: ");
                                    shown_1 += &shown(world, &reason, ' ', "").await?;
                                    Val::from(shown_1)
                                }),
                        )
                        .await?;
                    return Ok(Val::None);
                }
            }
        }
        put_item(
            world,
            &record,
            &text("delay"),
            call(
                world,
                "builtins:min",
                Args::new([
                    Val::Int(900),
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(30),
                            op(
                                world,
                                Op::Mul,
                                &world
                                    .call(&record, "get", Args::new([text("delay"), Val::Int(0)]))
                                    .await?,
                                &Val::Int(2),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        if ordered(
            world,
            &item(world, &record, &text("delay")).await?,
            &Val::Int(30),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            put_item(
                world,
                &record,
                &text("retry_at"),
                op(
                    world,
                    Op::Add,
                    &call(world, "cron.bot_chat_legacy:_now", Args::default()).await?,
                    &item(world, &record, &text("delay")).await?,
                )
                .await?,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.bot_chat_legacy:_malformed`
fn malformed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let missing = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([text("id"), text("home"), text("content")]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !(!(world
                    .is_instance(
                        &world.call(&record, "get", Args::new([key.clone()])).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
                    || !(world
                        .is_true(&world.call(&record, "get", Args::new([key.clone()])).await?)
                        .await?))
                {
                    continue;
                }
                all_1.push(key.clone());
            }
            all_1
        });
        if world.is_true(&missing).await? {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("malformed legacy bot-chat record (missing ");
                shown_4 += &shown(
                    world,
                    &world
                        .call(&text(", "), "join", Args::new([missing.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str("); not delivered");
                Val::from(shown_4)
            });
        }
        if !(world
            .is_instance(
                &{
                    let first_5 = world.call(&record, "get", Args::new([text("job")])).await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        NewDict::default().done()
                    }
                },
                &world.name("builtins:dict")?,
            )
            .await?)
        {
            return Ok(text(
                "malformed legacy bot-chat record (job is not an object); not delivered",
            ));
        }
        Ok(text(""))
    })
}

/// `cron.bot_chat_legacy:_dispose`
fn dispose(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let record = locals.take("record");
        let bot_chat_policy_platform = world
            .look_up("cron.scheduler_delivery:BOT_CHAT_POLICY_PLATFORM")
            .await?;
        let bot_chat_message = world
            .look_up("cron.scheduler_delivery:bot_chat_message")
            .await?;
        let warning_notifications_enabled = world
            .look_up("gateway.warning_notifications:warning_notifications_enabled")
            .await?;
        let load_user_config_effective = world
            .look_up("hermes_cli.config_effective:load_user_config_effective")
            .await?;
        let deliver_to_live_owner = world
            .look_up("bots.live_delivery:deliver_to_live_owner")
            .await?;
        let find_canonical_live_owner = world
            .look_up("bots.live_delivery:find_canonical_live_owner")
            .await?;
        let mut reason = Val::None;
        if world
            .is_true(&{
                reason = call(
                    world,
                    "cron.bot_chat_legacy:_malformed",
                    Args::new([record.clone()]),
                )
                .await?;
                reason.clone()
            })
            .await?
        {
            let job = world.call(&record, "get", Args::new([text("job")])).await?;
            let tracked = {
                let first_1 = Val::Bool(
                    world
                        .is_instance(&job, &world.name("builtins:dict")?)
                        .await?,
                );
                if world.is_true(&first_1).await? {
                    world
                        .call(&job, "get", Args::new([text("execution_id")]))
                        .await?
                } else {
                    first_1
                }
            };
            world
                .call(
                    &record,
                    "update",
                    Args::default()
                        .with(
                            "status",
                            if world.is_true(&tracked).await? {
                                text("failed")
                            } else {
                                text("ambiguous")
                            },
                        )
                        .with("error", reason.clone()),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        let home = world
            .call(
                &call(
                    world,
                    "cron.bot_chat_legacy:Path",
                    Args::new([item(world, &record, &text("home")).await?]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let for_failure = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&record, "get", Args::new([text("for_failure")]))
                .await?]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &home, &text("state.db")).await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&for_failure).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &warning_notifications_enabled,
                            "__call__",
                            Args::new([
                                bot_chat_policy_platform.clone(),
                                world
                                    .call(
                                        &load_user_config_effective,
                                        "__call__",
                                        Args::new([op(
                                            world,
                                            Op::Div,
                                            &home,
                                            &text("config.yaml"),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &record,
                    "update",
                    Args::default()
                        .with("status", text("suppressed"))
                        .with("error", Val::None),
                )
                .await?;
        } else {
            let mut owner = Val::None;
            let mut done_2 = block(async {
                owner = world
                    .call(
                        &find_canonical_live_owner,
                        "__call__",
                        Args::new([home.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                    done_2 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            if owner.is_none() {
                return Ok(Val::Bool(false));
            }
            let mut receipt = Val::None;
            let mut done_4 = block(async {
                receipt = world
                    .call(
                        &deliver_to_live_owner,
                        "__call__",
                        Args::new([
                            home.clone(),
                            owner.clone(),
                            world
                                .call(
                                    &bot_chat_message,
                                    "__call__",
                                    Args::new([
                                        {
                                            let first_5 = world
                                                .call(&record, "get", Args::new([text("job")]))
                                                .await?;
                                            if world.is_true(&first_5).await? {
                                                first_5
                                            } else {
                                                NewDict::default().done()
                                            }
                                        },
                                        item(world, &record, &text("content")).await?,
                                    ]),
                                )
                                .await?,
                        ])
                        .with("delivery_id", item(world, &record, &text("id")).await?)
                        .with(
                            "notification_category",
                            if world.is_true(&for_failure).await? {
                                text("diagnostic")
                            } else {
                                text("result")
                            },
                        ),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_4 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_6.clone());
                    done_4 = block(async {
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
                                    text(
                                        "Legacy Bot Chat pending record %s not handed off yet: %s",
                                    ),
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
                        call(
                            world,
                            "cron.bot_chat_legacy:_retry",
                            Args::new([record.clone(), exc.clone()]),
                        )
                        .await?;
                        return Ok(Flow::Return(Val::Bool(true)));
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            put_item(
                world,
                &record,
                &text("receipt_status"),
                world
                    .call(&receipt, "get", Args::new([text("status")]))
                    .await?,
            )
            .await?;
            let legacy_ack = Val::Bool(
                !(world
                    .is_true(
                        &world
                            .call(
                                &{
                                    let first_7 = world
                                        .call(&record, "get", Args::new([text("job")]))
                                        .await?;
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("execution_id")]),
                            )
                            .await?,
                    )
                    .await?)
                    && (equal(
                        world,
                        &world
                            .call(&receipt, "get", Args::new([text("status")]))
                            .await?,
                        &text("queued"),
                    )
                    .await?),
            );
            if world
                .is_true(
                    &world
                        .call(&receipt, "get", Args::new([text("admission_id")]))
                        .await?,
                )
                .await?
                || world.is_true(&legacy_ack).await?
            {
                world
                    .call(
                        &record,
                        "update",
                        Args::default()
                            .with("status", text("transferred"))
                            .with("error", Val::None)
                            .with(
                                "admission_id",
                                world
                                    .call(&receipt, "get", Args::new([text("admission_id")]))
                                    .await?,
                            ),
                    )
                    .await?;
            } else {
                reason = {
                    let first_9 = world
                        .call(&receipt, "get", Args::new([text("reason")]))
                        .await?;
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        {
                            let first_8 = world
                                .call(&receipt, "get", Args::new([text("error")]))
                                .await?;
                            if world.is_true(&first_8).await? {
                                first_8
                            } else {
                                text("no admission")
                            }
                        }
                    }
                };
                world
                    .call(
                        &record,
                        "update",
                        Args::default()
                            .with("status", text("failed"))
                            .with("error", {
                                let mut shown_10 = String::new();
                                shown_10.push_str("Bot Chat delivery refused: ");
                                shown_10 += &shown(world, &reason, ' ', "").await?;
                                Val::from(shown_10)
                            }),
                    )
                    .await?;
            }
        }
        Ok(Val::Bool(true))
    })
}

/// `cron.bot_chat_legacy:_settle_parked`
fn settle_parked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let job = locals.take("job");
        let record_delivery_result = world
            .look_up("cron.delivery_outcome:record_delivery_result")
            .await?;
        let settle_quietly = world
            .look_up("cron.delivery_outcome:settle_quietly")
            .await?;
        let get_job = world.look_up("cron.jobs:get_job").await?;
        let execution_id = item(world, &job, &text("execution_id")).await?;
        world
            .call(
                &settle_quietly,
                "__call__",
                Args::new([
                    world.call(&job, "get", Args::new([text("id")])).await?,
                    execution_id.clone(),
                ]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&record, "get", Args::new([text("for_failure")]))
                    .await?,
            )
            .await?
            || (equal(
                world,
                &item(world, &record, &text("status")).await?,
                &text("suppressed"),
            )
            .await?)
            || !(world
                .is_true(&world.call(&job, "get", Args::new([text("id")])).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let full_job = world
                .call(
                    &get_job,
                    "__call__",
                    Args::new([item(world, &job, &text("id")).await?]),
                )
                .await?;
            if !full_job.is_none() {
                world
                    .call(
                        &record_delivery_result,
                        "__call__",
                        Args::new([
                            full_job.clone(),
                            execution_id.clone(),
                            world
                                .call(&record, "get", Args::new([text("error")]))
                                .await?,
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.bot_chat_legacy:logger").await?,
                            "warning",
                            Args::new([
                                text("Cron delivery %s: incident update failed"),
                                execution_id.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.bot_chat_legacy:_records", records),
    code!("cron.bot_chat_legacy:_retry", retry),
    code!("cron.bot_chat_legacy:_malformed", malformed),
    code!("cron.bot_chat_legacy:_dispose", dispose),
    code!("cron.bot_chat_legacy:_settle_parked", settle_parked),
];
