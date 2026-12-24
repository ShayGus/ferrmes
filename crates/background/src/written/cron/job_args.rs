//! `cron.job_args` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.job_args:_first_fire_within_thread_horizon`
fn first_fire_within_thread_horizon(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        let timezone = locals.take("timezone");
        if !world.is_true(&schedule).await? {
            return Ok(Val::Bool(false));
        }
        let mut parsed = Val::None;
        if world
            .is_instance(&schedule, &world.name("builtins:dict")?)
            .await?
        {
            parsed = schedule.clone();
        } else {
            parsed = Val::None;
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let parse_schedule = world.look_up("cron.jobs:parse_schedule").await?;
                parsed = world
                    .call(
                        &parse_schedule,
                        "__call__",
                        Args::new([schedule.clone()]).with("timezone", timezone.clone()),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if !(world
            .is_instance(&parsed, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world
                    .call(&parsed, "get", Args::new([text("kind")]))
                    .await?,
                &text("once"),
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let run_at = world
            .call(&parsed, "get", Args::new([text("run_at")]))
            .await?;
        if !world.is_true(&run_at).await? {
            return Ok(Val::Bool(false));
        }
        let mut fire_at = Val::None;
        let mut done_3 = block(async {
            fire_at = world
                .call(
                    &world.look_up("cron.job_args:datetime").await?,
                    "fromisoformat",
                    Args::new([call(world, "builtins:str", Args::new([run_at.clone()])).await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let now = world
            .call(
                &world.look_up("cron.job_args:hermes_time").await?,
                "now",
                Args::default(),
            )
            .await?;
        if world.get(&fire_at, "tzinfo").await?.is_none() {
            fire_at = world
                .call(
                    &fire_at,
                    "replace",
                    Args::default().with("tzinfo", world.get(&now, "tzinfo").await?),
                )
                .await?;
        }
        let delta = op(world, Op::Sub, &fire_at, &now).await?;
        Ok(Val::Bool('compare: {
            let side_7 = call(world, "cron.job_args:timedelta", Args::new([Val::Int(0)])).await?;
            let side_5 = delta.clone();
            if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_6 = call(
                world,
                "cron.job_args:timedelta",
                Args::default().with(
                    "minutes",
                    world
                        .look_up("cron.job_args:_THREAD_HORIZON_MINUTES")
                        .await?,
                ),
            )
            .await?;
            if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }))
    })
}

/// `cron.job_args:_origin_from_env`
fn origin_from_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let schedule = locals.take("schedule");
        let timezone = locals.take("timezone");
        let async_delivery_supported = world
            .look_up("gateway.session_context:async_delivery_supported")
            .await?;
        let get_session_env = world
            .look_up("gateway.session_context:get_session_env")
            .await?;
        let origin_platform = world
            .call(
                &get_session_env,
                "__call__",
                Args::new([text("HERMES_SESSION_PLATFORM")]),
            )
            .await?;
        let origin_chat_id = world
            .call(
                &get_session_env,
                "__call__",
                Args::new([text("HERMES_SESSION_CHAT_ID")]),
            )
            .await?;
        if !(world.is_true(&origin_platform).await? && world.is_true(&origin_chat_id).await?) {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .call(&async_delivery_supported, "__call__", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut thread_id = {
            let first_1 = world
                .call(
                    &get_session_env,
                    "__call__",
                    Args::new([text("HERMES_SESSION_THREAD_ID")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        };
        if world.is_true(&thread_id).await?
            && (equal(world, &origin_platform, &text("slack")).await?)
        {
            let message_id = {
                let first_2 = world
                    .call(
                        &get_session_env,
                        "__call__",
                        Args::new([text("HERMES_SESSION_MESSAGE_ID")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::None
                }
            };
            if world.is_true(&message_id).await?
                && (equal(
                    world,
                    &call(world, "builtins:str", Args::new([thread_id.clone()])).await?,
                    &call(world, "builtins:str", Args::new([message_id.clone()])).await?,
                )
                .await?)
            {
                if world
                    .is_true(
                        &call(
                            world,
                            "cron.job_args:_first_fire_within_thread_horizon",
                            Args::new([schedule.clone(), timezone.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world.call(&world.look_up("cron.job_args:logger").await?, "debug", Args::new([text("Cron origin: keeping synthetic Slack thread_id=%s — first fire is within the conversation horizon"), thread_id.clone()])).await?;
                } else {
                    world.call(&world.look_up("cron.job_args:logger").await?, "debug", Args::new([text("Cron origin: dropping synthetic per-message Slack thread_id=%s (== creation message id)"), thread_id.clone()])).await?;
                    thread_id = Val::None;
                }
            }
        }
        if world.is_true(&thread_id).await? {
            world
                .call(
                    &world.look_up("cron.job_args:logger").await?,
                    "debug",
                    Args::new([
                        text("Cron origin captured thread_id=%s for %s:%s"),
                        thread_id.clone(),
                        origin_platform.clone(),
                        origin_chat_id.clone(),
                    ]),
                )
                .await?;
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.put(text("platform"), origin_platform.clone());
            new_3.put(text("chat_id"), origin_chat_id.clone());
            new_3.put(text("chat_name"), {
                let first_4 = world
                    .call(
                        &get_session_env,
                        "__call__",
                        Args::new([text("HERMES_SESSION_CHAT_NAME")]),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::None
                }
            });
            new_3.put(text("thread_id"), thread_id.clone());
            new_3.put(text("user_id"), {
                let first_5 = world
                    .call(
                        &get_session_env,
                        "__call__",
                        Args::new([text("HERMES_SESSION_USER_ID")]),
                    )
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::None
                }
            });
            new_3.put(text("scope_id"), {
                let first_6 = world
                    .call(
                        &get_session_env,
                        "__call__",
                        Args::new([text("HERMES_SESSION_SCOPE_ID")]),
                    )
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    Val::None
                }
            });
            new_3.done()
        })
    })
}

/// `cron.job_args:_clean_str_list`
fn clean_str_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut items = locals.take("items");
        if items.is_none() {
            return Ok(list(vec![]));
        }
        if world
            .is_instance(&items, &world.name("builtins:str")?)
            .await?
        {
            items = list(vec![items.clone()]);
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &items).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let i = thing_6;
                            all_4.push(
                                world
                                    .call(
                                        &call(world, "builtins:str", Args::new([i.clone()]))
                                            .await?,
                                        "strip",
                                        Args::default(),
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
                let s = thing_3;
                if !world.is_true(&s).await? {
                    continue;
                }
                all_1.push(s.clone());
            }
            all_1
        }))
    })
}

/// `cron.job_args:_normalize_deliver_param`
fn normalize_deliver_param(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            return Ok({
                let first_1 = world
                    .call(
                        &text(","),
                        "join",
                        Args::new([call(
                            world,
                            "cron.job_args:_clean_str_list",
                            Args::new([value.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            });
        }
        Ok({
            let first_2 = world
                .call(
                    &call(world, "builtins:str", Args::new([value.clone()])).await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                Val::None
            }
        })
    })
}

/// `cron.job_args:_validate_bot_chat_deliver`
fn validate_bot_chat_deliver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deliver = locals.take("deliver");
        if !world.is_true(&deliver).await? {
            return Ok(Val::None);
        }
        let mut parse_bot_chat_deliver_token = Val::None;
        let mut normalize_profile_name = Val::None;
        let mut profile_exists = Val::None;
        let mut done_1 = block(async {
            parse_bot_chat_deliver_token = world
                .look_up("cron.scheduler_delivery:parse_bot_chat_deliver_token")
                .await?;
            normalize_profile_name = world
                .look_up("hermes_cli.profiles:normalize_profile_name")
                .await?;
            profile_exists = world.look_up("hermes_cli.profiles:profile_exists").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut canon = Val::None;
        let mut each_3 = Each::of(
            world,
            &world
                .call(
                    &call(world, "builtins:str", Args::new([deliver.clone()])).await?,
                    "split",
                    Args::new([text(",")]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let part = thing_4;
            let profile_arg = world
                .call(
                    &parse_bot_chat_deliver_token,
                    "__call__",
                    Args::new([world.call(&part, "strip", Args::default()).await?]),
                )
                .await?;
            if !world.is_true(&profile_arg).await? {
                continue;
            }
            let mut done_5 = block(async {
                canon = world
                    .call(
                        &normalize_profile_name,
                        "__call__",
                        Args::new([profile_arg.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Return({
                            let mut shown_7 = String::new();
                            shown_7.push_str("invalid bot-chat profile name '");
                            shown_7 += &shown(world, &profile_arg, ' ', "").await?;
                            shown_7.push_str("'");
                            Val::from(shown_7)
                        }));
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
            if !(world
                .is_true(
                    &world
                        .call(&profile_exists, "__call__", Args::new([canon.clone()]))
                        .await?,
                )
                .await?)
            {
                return Ok({
                    let mut shown_8 = String::new();
                    shown_8.push_str("bot-chat delivery profile '");
                    shown_8 += &shown(world, &profile_arg, ' ', "").await?;
                    shown_8.push_str("' not found on this gateway's machine. Bot Chat delivery is machine-local — use a profile that exists here (hermes profile list), or omit the name (deliver='bot-chat') for the job's own profile.");
                    Val::from(shown_8)
                });
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.job_args:_first_fire_within_thread_horizon",
        first_fire_within_thread_horizon
    ),
    code!("cron.job_args:_origin_from_env", origin_from_env),
    code!("cron.job_args:_clean_str_list", clean_str_list),
    code!(
        "cron.job_args:_normalize_deliver_param",
        normalize_deliver_param
    ),
    code!(
        "cron.job_args:_validate_bot_chat_deliver",
        validate_bot_chat_deliver
    ),
];
