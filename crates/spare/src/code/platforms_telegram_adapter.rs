//! `plugins.platforms.telegram.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.adapter:_await_with_thread_deadline`
fn await_with_thread_deadline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let awaitable = locals.take("awaitable");
        let timeout = locals.take("timeout");
        let on_abandon = locals.take("on_abandon");
        let label = locals.take("label");
        let dump_on_blocked_loop = locals.take("dump_on_blocked_loop");
        let result = world
            .wait(
                call(
                    world,
                    "plugins.platforms.telegram.adapter:run_bounded_async",
                    Args::new([awaitable.clone(), timeout.clone()])
                        .with("label", label.clone())
                        .with("on_abandon", on_abandon.clone())
                        .with("dump_on_blocked_loop", dump_on_blocked_loop.clone()),
                )
                .await?,
            )
            .await?;
        if world
            .is_true(&world.get(&result, "timed_out").await?)
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TimeoutError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("timed out after ");
                        shown_1 += &shown(world, &timeout, ' ', ".0f").await?;
                        shown_1.push_str("s (");
                        shown_1 += &shown(world, &label, ' ', "").await?;
                        shown_1.push_str(")");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world.get(&result, "value").await
    })
}

/// `plugins.platforms.telegram.adapter:_shutdown_abandoned_app`
fn shutdown_abandoned_app(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let app = locals.take("app");
        if app.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world
                .wait(world.call(&app, "shutdown", Args::default()).await?)
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([text("Abandoned Telegram app.shutdown() failed")])
                                .with("exc_info", error_2.clone()),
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
        let bot = call(
            world,
            "builtins:getattr",
            Args::new([app.clone(), text("bot"), Val::None]),
        )
        .await?;
        let mut result = Val::None;
        let mut each_3 = Each::of(world, &{
            let first_5 = if !bot.is_none() {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([bot.clone(), text("_request"), Val::None]),
                )
                .await?
            } else {
                Val::None
            };
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let request = thing_4;
            let shutdown = call(
                world,
                "builtins:getattr",
                Args::new([request.clone(), text("shutdown"), Val::None]),
            )
            .await?;
            if shutdown.is_none() {
                continue;
            }
            let mut done_6 = block(async {
                result = world.call(&shutdown, "__call__", Args::default()).await?;
                if world
                    .is_true(
                        &call(world, "asyncio:iscoroutine", Args::new([result.clone()])).await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &call(world, "asyncio:isfuture", Args::new([result.clone()])).await?,
                        )
                        .await?
                {
                    world.wait(result.clone()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_6 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.telegram.adapter:logger")
                                    .await?,
                                "debug",
                                Args::new([text("Abandoned Telegram request shutdown failed")])
                                    .with("exc_info", error_7.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._normalize_chat_type`
fn telegram_adapter_normalize_chat_type(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat_type = locals.take("chat_type");
        let is_forum = locals.take("is_forum");
        let normalized = {
            let first_1 = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_2 = chat_type.clone();
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("dm")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("dm")
            }
        };
        if equal(world, &normalized, &text("private")).await? {
            return Ok(text("dm"));
        }
        if equal(world, &normalized, &text("supergroup")).await? {
            return Ok(if world.is_true(&is_forum).await? {
                text("forum")
            } else {
                text("group")
            });
        }
        Ok(normalized.clone())
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._is_callback_user_authorized`
fn telegram_adapter_is_callback_user_authorized(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let user_id = locals.take("user_id");
        let chat_id = locals.take("chat_id");
        let chat_type = locals.take("chat_type");
        let thread_id = locals.take("thread_id");
        let user_name = locals.take("user_name");
        let normalized_user_id = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = user_id.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&normalized_user_id).await? {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "plugins.platforms.telegram.adapter:refresh_telegram_gates",
            Args::new([this.clone()]),
        )
        .await?;
        let normalized_chat_type = world
            .call(
                &this,
                "_normalize_chat_type",
                Args::new([chat_type.clone()]).with("is_forum", Val::Bool(!thread_id.is_none())),
            )
            .await?;
        if !call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_authorization_check"), Val::None]),
        )
        .await?
        .is_none()
        {
            let injected = world
                .call(
                    &this,
                    "_is_sender_authorized",
                    Args::new([normalized_user_id.clone()])
                        .with("chat_type", normalized_chat_type.clone())
                        .with(
                            "chat_id",
                            call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_2 = chat_id.clone();
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        normalized_user_id.clone()
                                    }
                                }]),
                            )
                            .await?,
                        )
                        .with(
                            "thread_id",
                            if !thread_id.is_none() {
                                call(world, "builtins:str", Args::new([thread_id.clone()])).await?
                            } else {
                                Val::None
                            },
                        ),
                )
                .await?;
            if !injected.is_none() {
                return Ok(injected.clone());
            }
        }
        let auth_fn = world
            .call(&this, "_legacy_runner_auth_fn", Args::default())
            .await?;
        if !auth_fn.is_none() {
            let mut done_3 = block(async {
                let sessionsource = world.look_up("gateway.session:SessionSource").await?;
                let source = world
                    .call(
                        &sessionsource,
                        "__call__",
                        Args::default()
                            .with(
                                "platform",
                                world
                                    .get(
                                        &world
                                            .look_up("plugins.platforms.telegram.adapter:Platform")
                                            .await?,
                                        "TELEGRAM",
                                    )
                                    .await?,
                            )
                            .with(
                                "chat_id",
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_4 = chat_id.clone();
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            normalized_user_id.clone()
                                        }
                                    }]),
                                )
                                .await?,
                            )
                            .with("chat_type", normalized_chat_type.clone())
                            .with("user_id", normalized_user_id.clone())
                            .with(
                                "user_name",
                                if world.is_true(&user_name).await? {
                                    world
                                        .call(
                                            &call(
                                                world,
                                                "builtins:str",
                                                Args::new([user_name.clone()]),
                                            )
                                            .await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?
                                } else {
                                    Val::None
                                },
                            )
                            .with(
                                "thread_id",
                                if !thread_id.is_none() {
                                    call(world, "builtins:str", Args::new([thread_id.clone()]))
                                        .await?
                                } else {
                                    Val::None
                                },
                            ),
                    )
                    .await?;
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&auth_fn, "__call__", Args::new([source.clone()]))
                            .await?]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "debug", Args::new([text("[Telegram] Falling back to env-only callback auth for user %s"), normalized_user_id.clone()]).with("exc_info", error_5.clone())).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let decision = world
            .call(
                &this,
                "_env_allowlist_decision",
                Args::new([normalized_user_id.clone()]),
            )
            .await?;
        if decision.is_none() {
            return Ok(Val::Bool(
                contains(
                    world,
                    &set(world, vec![text("true"), text("1"), text("yes")]).await?,
                    &world
                        .call(
                            &call(
                                world,
                                "plugins.platforms.telegram.adapter:_scoped_gate_env",
                                Args::new([text("GATEWAY_ALLOW_ALL_USERS")]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
            ));
        }
        Ok(decision.clone())
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._should_pass_unauthorized_dm_for_pairing`
fn telegram_adapter_should_pass_unauthorized_dm_for_pairing(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        if !equal(world, &world.get(&source, "chat_type").await?, &text("dm")).await? {
            return Ok(Val::Bool(false));
        }
        let runner = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), text("_message_handler"), Val::None]),
                    )
                    .await?,
                    text("__self__"),
                    Val::None,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), text("gateway_runner"), Val::None]),
                )
                .await?
            }
        };
        let behavior_fn = call(
            world,
            "builtins:getattr",
            Args::new([
                runner.clone(),
                text("_get_unauthorized_dm_behavior"),
                Val::None,
            ]),
        )
        .await?;
        if world
            .is_true(&call(world, "builtins:callable", Args::new([behavior_fn.clone()])).await?)
            .await?
        {
            let mut done_2 = block(async {
                let profile = {
                    let first_3 = call(
                        world,
                        "builtins:getattr",
                        Args::new([source.clone(), text("profile"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([this.clone(), text("_owner_profile"), Val::None]),
                        )
                        .await?
                    }
                };
                return Ok(Flow::Return(Val::Bool(
                    !equal(
                        world,
                        &world
                            .call(
                                &behavior_fn,
                                "__call__",
                                Args::new([world
                                    .get(
                                        &world
                                            .look_up("plugins.platforms.telegram.adapter:Platform")
                                            .await?,
                                        "TELEGRAM",
                                    )
                                    .await?])
                                .with("profile", profile.clone()),
                            )
                            .await?,
                        &text("ignore"),
                    )
                    .await?,
                )));
            })
            .await;
            if let Err(error_4) = &done_2 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "debug", Args::new([text("[Telegram] Failed to resolve unauthorized DM behavior; falling back to adapter-local override")]).with("exc_info", error_4.clone())).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let extra = {
            let first_5 = call(
                world,
                "builtins:getattr",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), text("config"), Val::None]),
                    )
                    .await?,
                    text("extra"),
                    Val::None,
                ]),
            )
            .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                NewDict::default().done()
            }
        };
        Ok(Val::Bool(
            contains(
                world,
                &Val::tuple([text("pair"), text("decline")]),
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([world
                                        .call(
                                            &extra,
                                            "get",
                                            Args::new([text("unauthorized_dm_behavior"), text("")]),
                                        )
                                        .await?]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._is_user_authorized_from_message`
fn telegram_adapter_is_user_authorized_from_message(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        call(
            world,
            "plugins.platforms.telegram.adapter:refresh_telegram_gates",
            Args::new([this.clone()]),
        )
        .await?;
        let source = world
            .call(
                &this,
                "_source_from_message_for_auth",
                Args::new([message.clone()]),
            )
            .await?;
        let user_id = world.get(&source, "user_id").await?;
        if !world.is_true(&user_id).await? {
            return Ok(Val::Bool(true));
        }
        let mut authorized = Val::None;
        let is_group = Val::Bool(
            contains(
                world,
                &Val::tuple([text("group"), text("forum"), text("channel")]),
                &{
                    let first_1 = world.get(&source, "chat_type").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
            )
            .await?,
        );
        let lists = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &if world.is_true(&is_group).await? {
                    Val::tuple([text("allow_from"), text("group_allow_from")])
                } else {
                    Val::tuple([text("allow_from")])
                },
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let key = thing_4;
                all_2.push(
                    world
                        .call(
                            &world.get(&this, "config.extra").await?,
                            "get",
                            Args::new([key.clone()]),
                        )
                        .await?,
                );
            }
            all_2
        });
        let adapter_allow_from = if {
            let mut found_5 = true;
            let mut each_7 = Each::of(world, &lists).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let v = thing_8;
                if !v.is_none() {
                    found_5 = false;
                    break 'search_6;
                }
            }
            found_5
        } {
            Val::None
        } else {
            world
                .call(
                    &call(world, "builtins:set", Args::default()).await?,
                    "union",
                    Args::default()
                        .all(
                            &call(
                                world,
                                "builtins:map",
                                Args::new([
                                    world
                                        .look_up(
                                            "plugins.platforms.telegram.adapter:_coerce_allow_set",
                                        )
                                        .await?,
                                    lists.clone(),
                                ]),
                            )
                            .await?,
                            world,
                        )
                        .await?,
                )
                .await?
        };
        if !adapter_allow_from.is_none()
            && world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &set(world, vec![user_id.clone(), text("*")]).await?,
                        &adapter_allow_from,
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let callback_auth = world
            .call(
                &world.get(&this, "__dict__").await?,
                "get",
                Args::new([text("_is_callback_user_authorized")]),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([callback_auth.clone()]),
                )
                .await?,
            )
            .await?
        {
            let scope_9 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                authorized = call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &callback_auth,
                            "__call__",
                            Args::new([user_id.clone()])
                                .with("chat_id", world.get(&source, "chat_id").await?)
                                .with("chat_type", world.get(&source, "chat_type").await?)
                                .with("thread_id", world.get(&source, "thread_id").await?)
                                .with("user_name", world.get(&source, "user_name").await?),
                        )
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_9, done_10).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if authorized.is_none() {
            let auth_fn = world
                .call(&this, "_legacy_runner_auth_fn", Args::default())
                .await?;
            let has_callback = Val::Bool(
                !call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), text("_authorization_check"), Val::None]),
                )
                .await?
                .is_none(),
            );
            if world.is_true(&has_callback).await? || !auth_fn.is_none() {
                if adapter_allow_from.is_none()
                    && !(world
                        .is_true(
                            &world
                                .call(&this, "_telegram_auth_env_configured", Args::default())
                                .await?,
                        )
                        .await?)
                {
                    return Ok(Val::Bool(true));
                }
                let decision = if world.is_true(&has_callback).await? {
                    world
                        .call(
                            &this,
                            "_is_sender_authorized",
                            Args::new([user_id.clone()])
                                .with("chat_type", world.get(&source, "chat_type").await?)
                                .with("chat_id", world.get(&source, "chat_id").await?)
                                .with("is_bot", world.get(&source, "is_bot").await?)
                                .with("thread_id", world.get(&source, "thread_id").await?),
                        )
                        .await?
                } else {
                    Val::None
                };
                if !decision.is_none() {
                    authorized = decision.clone();
                } else if !auth_fn.is_none() {
                    let mut done_11 = block(async {
                        authorized = call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(&auth_fn, "__call__", Args::new([source.clone()]))
                                .await?]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_12) = &done_11 {
                        let error_12 = error_12.clone();
                        if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                            done_11 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "debug", Args::new([text("[Telegram] Falling back to env-only auth for user %s"), user_id.clone()]).with("exc_info", error_12.clone())).await?;
Ok(Flow::Next)
}).await;
                        }
                    }
                    match done_11? {
                        Flow::Next => {}
                        Flow::Return(value) => return Ok(value),
                        Flow::Break | Flow::Continue => {}
                    }
                }
            }
        }
        if authorized.is_none() {
            authorized = world
                .call(
                    &this,
                    "_env_allowlist_decision",
                    Args::new([user_id.clone()]),
                )
                .await?;
            if authorized.is_none() && adapter_allow_from.is_none() {
                return Ok(Val::Bool(true));
            }
        }
        if world.is_true(&authorized).await? {
            return Ok(Val::Bool(true));
        }
        world
            .call(
                &this,
                "_should_pass_unauthorized_dm_for_pairing",
                Args::new([source.clone()]),
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._message_thread_id_for_send`
fn telegram_adapter_message_thread_id_for_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let thread_id = locals.take("thread_id");
        if !world.is_true(&thread_id).await?
            || (equal(
                world,
                &call(world, "builtins:str", Args::new([thread_id.clone()])).await?,
                &world.get(&cls, "_GENERAL_TOPIC_THREAD_ID").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(world, "builtins:int", Args::new([thread_id.clone()])).await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._send_with_dm_topic_reply_anchor_retry`
fn telegram_adapter_send_with_dm_topic_reply_anchor_retry(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let send_fn = locals.take("send_fn");
        let mut send_kwargs = locals.take("send_kwargs");
        let metadata = locals.take("metadata");
        let media_label = locals.take("media_label");
        let reset_media = locals.take("reset_media");
        let deadline = locals.take("deadline");
        let mut same_thread_retried = locals.take("same_thread_retried");
        let scope_1 = world
            .call(
                &this,
                "_media_send_slot",
                Args::new([world
                    .call(&send_kwargs, "get", Args::new([text("chat_id")]))
                    .await?]),
            )
            .await?;
        enter_async(world, &scope_1).await?;
        let done_2 = block(async {
let mut send_err = Val::None;
let mut gone = Val::None;
loop {
let mut done_3 = block(async {
return Ok(Flow::Return(world.wait(call(world, "plugins.platforms.telegram.adapter:_await_with_thread_deadline", Args::new([world.call(&send_fn, "__call__", Args::default().all_named(&send_kwargs, world).await?).await?]).with("timeout", { let first_4 = deadline.clone();
if world.is_true(&first_4).await? { first_4 } else { world.look_up("plugins.platforms.telegram.adapter:_MEDIA_SEND_DEADLINE").await? } }).with("label", text("telegram-media-send")).with("dump_on_blocked_loop", Val::Bool(false))).await?).await?));
}).await;
if let Err(error_5) = &done_3 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
send_err = Val::from(error_5.clone());
done_3 = block(async {
gone = { let first_6 = call(world, "plugins.platforms.telegram.adapter:dead_topic_may_reroute", Args::new([world.call(&send_kwargs, "get", Args::new([text("chat_id")])).await?, metadata.clone()])).await?;
if world.is_true(&first_6).await? { call(world, "plugins.platforms.telegram.adapter:topic_gone", Args::new([world.call(&send_kwargs, "get", Args::new([text("chat_id")])).await?, send_err.clone()])).await? } else { first_6 } };
if world.is_true(&world.call(&this, "_should_retry_without_dm_topic_reply_anchor", Args::new([send_err.clone(), metadata.clone(), world.call(&send_kwargs, "get", Args::new([text("reply_to_message_id")])).await?])).await?).await? {
send_kwargs = { let new_7 = NewDict::default();
new_7.all(&send_kwargs, world).await?;
new_7.put(text("reply_to_message_id"), Val::None);
new_7.done() };
} else if world.is_true(&gone).await? && world.is_true(&world.call(&send_kwargs, "get", Args::new([text("message_thread_id")])).await?).await? && !world.is_true(&same_thread_retried).await? {
same_thread_retried = Val::Bool(true);
} else if world.is_true(&gone).await? && (world.is_true(&world.call(&send_kwargs, "get", Args::new([text("message_thread_id")])).await?).await? || world.is_true(&world.call(&send_kwargs, "get", Args::new([text("direct_messages_topic_id")])).await?).await?) {
send_kwargs = call(world, "plugins.platforms.telegram.adapter:dead_topic_retry_kwargs", Args::new([send_kwargs.clone()])).await?;
world.call(&this, "_prune_stale_dm_topic_binding", Args::new([world.call(&send_kwargs, "get", Args::new([text("chat_id")])).await?, world.call(&this, "_metadata_thread_id", Args::new([metadata.clone()])).await?]).with("metadata", metadata.clone())).await?;
}
else {
return Err(error_5.clone());
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Telegram %s rejected (%s), retrying with routing %s"), world.get(&this, "name").await?, media_label.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([send_err.clone()])).await?, { let new_8 = NewDict::default();
let mut each_9 = Each::of(world, &Val::tuple([text("message_thread_id"), text("direct_messages_topic_id"), text("reply_to_message_id")])).await?;
while let Some(thing_10) = each_9.next(world).await? {
let k = thing_10;
new_8.put(k.clone(), world.call(&send_kwargs, "get", Args::new([k.clone()])).await?);
}
new_8.done() }])).await?;
if !reset_media.is_none() {
world.call(&reset_media, "__call__", Args::default()).await?;
}
Ok(Flow::Next)
}).await;
}
}
match done_3? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break | Flow::Continue => continue,
}
}
}).await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._drain_polling_connections`
fn telegram_adapter_drain_polling_connections(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world.is_true(&world.get(&this, "_app").await?).await?
            && world.is_true(&world.get(&this, "_app.bot").await?).await?)
        {
            return Ok(Val::None);
        }
        let mut polling_req = Val::None;
        let mut done_1 = block(async {
            polling_req = item(
                world,
                &world.get(&this, "_app.bot._request").await?,
                &Val::Int(0),
            )
            .await?;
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
        if !(world
            .is_true(
                &world
                    .wait(
                        world
                            .call(
                                &this,
                                "_bounded_request_step",
                                Args::new([
                                    world
                                        .call(&polling_req, "shutdown", Args::default())
                                        .await?,
                                    text("Polling request shutdown failed/timed out (non-fatal)"),
                                ]),
                            )
                            .await?,
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &this,
                    "_orphan_and_rebuild_polling_client",
                    Args::new([polling_req.clone()]),
                )
                .await?;
        }
        if world.is_true(&world.wait(world.call(&this, "_bounded_request_step", Args::new([world.call(&polling_req, "initialize", Args::default()).await?, text("Polling request re-initialize failed/timed out (non-fatal)")])).await?).await?).await? {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "debug", Args::new([text("[%s] Polling request pool drained before reconnect"), world.get(&this, "name").await?])).await?;
}
else {
world.call(&this, "_orphan_and_rebuild_polling_client", Args::new([polling_req.clone()])).await?;
}
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._bounded_request_step`
fn telegram_adapter_bounded_request_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let awaitable = locals.take("awaitable");
        let failure_msg = locals.take("failure_msg");
        let mut done_1 = block(async {
            world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:_await_with_thread_deadline",
                        Args::new([awaitable.clone()]).with(
                            "timeout",
                            world
                                .look_up("plugins.platforms.telegram.adapter:_DRAIN_TIMEOUT")
                                .await?,
                        ),
                    )
                    .await?,
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([
                                op(world, Op::Add, &text("[%s] "), &failure_msg).await?,
                                world.get(&this, "name").await?,
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._orphan_and_rebuild_polling_client`
fn telegram_adapter_orphan_and_rebuild_polling_client(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let polling_req = locals.take("polling_req");
        let old = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([polling_req.clone(), text("_client"), Val::None]),
            )
            .await?,
        );
        let build = call(
            world,
            "builtins:getattr",
            Args::new([polling_req.clone(), text("_build_client"), Val::None]),
        )
        .await?;
        if old.get().is_none()
            || !(world
                .is_true(&call(world, "builtins:callable", Args::new([build.clone()])).await?)
                .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([old.get(), text("is_closed"), Val::Bool(true)]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world
                .set(
                    &polling_req,
                    "_client",
                    world.call(&build, "__call__", Args::default()).await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] Failed to rebuild polling HTTP client after hung drain"),
                                world.get(&this.get(), "name").await?,
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Replaced wedged getUpdates HTTP client after drain timeout (likely CLOSE-WAIT socket)"), world.get(&this.get(), "name").await?])).await?;
        let orphan_aclose = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._orphan_and_rebuild_polling_client.<locals>._orphan_aclose", &["async"], telegram_adapter_orphan_and_rebuild_polling_client_orphan_aclose, vec![], &[("old", &old), ("self", &this)]);
        let mut done_3 = block(async {
            let task = call(
                world,
                "asyncio:ensure_future",
                Args::new([world
                    .call(&orphan_aclose, "__call__", Args::default())
                    .await?]),
            )
            .await?;
            world
                .call(
                    &world.get(&this.get(), "_background_tasks").await?,
                    "add",
                    Args::new([task.clone()]),
                )
                .await?;
            world
                .call(
                    &task,
                    "add_done_callback",
                    Args::new([world.get(&this.get(), "_background_tasks.discard").await?]),
                )
                .await?;
            world
                .call(
                    &task,
                    "add_done_callback",
                    Args::new([world
                        .look_up("plugins.platforms.telegram.adapter:_consume_abandoned_task")
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._orphan_and_rebuild_polling_client.<locals>._orphan_aclose`
fn telegram_adapter_orphan_and_rebuild_polling_client_orphan_aclose(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let old = locals.shared("old");
        let this = locals.shared("self");
        let mut done_1 = block(async {
            let aclose = call(
                world,
                "builtins:getattr",
                Args::new([old.get(), text("aclose"), Val::None]),
            )
            .await?;
            if !(world
                .is_true(&call(world, "builtins:callable", Args::new([aclose.clone()])).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:_await_with_thread_deadline",
                        Args::new([world.call(&aclose, "__call__", Args::default()).await?]).with(
                            "timeout",
                            world
                                .look_up("plugins.platforms.telegram.adapter:_DRAIN_TIMEOUT")
                                .await?,
                        ),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] Orphan polling client aclose failed (non-fatal)"),
                                world.get(&this.get(), "name").await?,
                            ])
                            .with("exc_info", error_2.clone()),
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
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._record_polling_progress`
fn telegram_adapter_record_polling_progress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let generation = locals.take("generation");
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
            || !(world
                .is_true(&world.get(&this, "_polling_progress_accepting").await?)
                .await?)
            || (!equal(
                world,
                &generation,
                &world.get(&this, "_polling_generation").await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "_polling_progress_event").await?,
                        "is_set",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            let state = if world
                .is_true(&world.get(&this, "_polling_network_error_count").await?)
                .await?
            {
                text("recovered")
            } else {
                text("confirmed healthy")
            };
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[%s] Telegram polling %s: getUpdates progressing (generation %d)"),
                        world.get(&this, "name").await?,
                        state.clone(),
                        generation.clone(),
                    ]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "_polling_progress_event").await?,
                "set",
                Args::default(),
            )
            .await?;
        world
            .set(
                &this,
                "_polling_last_progress_monotonic",
                call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_polling_network_error_count", Val::Int(0))
            .await?;
        world
            .call(
                &this,
                "_note_conflict_quiet_progress",
                Args::new([world.get(&this, "_polling_last_progress_monotonic").await?]),
            )
            .await?;
        call(
            world,
            "plugins.platforms.telegram.adapter:mark_send_path_recovered",
            Args::new([this.clone()]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._observe_polling_request_result`
fn telegram_adapter_observe_polling_request_result(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let request = locals.take("request");
        let generation = locals.take("generation");
        let result = locals.take("result");
        let [part_1, part_2] = unpack(world, &result).await?;
        let status_code = part_1;
        let payload = part_2;
        if generation.is_none()
            || !('compare: {
                let side_5 = Val::Int(200);
                let side_3 = status_code.clone();
                if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_4 = Val::Int(300);
                if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return Ok(Val::None);
        }
        let mut envelope = Val::None;
        let mut done_6 = block(async {
            envelope = world
                .call(&request, "parse_json_payload", Args::new([payload.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_6 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_instance(&envelope, &world.name("builtins:dict")?)
            .await?
            && matches!(
                world
                    .call(&envelope, "get", Args::new([text("ok")]))
                    .await?,
                Val::Bool(true)
            )
            && (contains(world, &envelope, &text("result")).await?)
        {
            if world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_record_polling_progress",
                            Args::new([generation.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &this,
                        "_record_updates_received",
                        Args::new([world
                            .call(&envelope, "get", Args::new([text("result")]))
                            .await?]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._record_updates_received`
fn telegram_adapter_record_updates_received(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let result = locals.take("result");
        if world
            .is_instance(&result, &world.name("builtins:list")?)
            .await?
            && world.is_true(&result).await?
        {
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "_updates_received_total").await?,
                &call(world, "builtins:len", Args::new([result.clone()])).await?,
            )
            .await?;
            world.set(&own_1, "_updates_received_total", new).await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._drain_general_connections_after_pool_timeout`
fn telegram_adapter_drain_general_connections_after_pool_timeout(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut bot = call(
            world,
            "builtins:getattr",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), text("_app"), Val::None]),
                )
                .await?,
                text("bot"),
                Val::None,
            ]),
        )
        .await?;
        if bot.is_none() {
            bot = call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), text("_bot"), Val::None]),
            )
            .await?;
        }
        if bot.is_none() {
            return Ok(Val::None);
        }
        let mut general_req = Val::None;
        let mut done_1 = block(async {
            general_req = item(world, &world.get(&bot, "_request").await?, &Val::Int(1)).await?;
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
        let scope_3 = world
            .call(&this, "_get_general_request_drain_lock", Args::default())
            .await?;
        enter_async(world, &scope_3).await?;
        let done_4 = block(async {
world.wait(world.call(&this, "_bounded_request_step", Args::new([world.call(&general_req, "shutdown", Args::default()).await?, text("General request shutdown failed/timed out after pool timeout (non-fatal)")])).await?).await?;
if world.is_true(&world.wait(world.call(&this, "_bounded_request_step", Args::new([world.call(&general_req, "initialize", Args::default()).await?, text("General request re-initialize failed/timed out after pool timeout (non-fatal)")])).await?).await?).await? {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] General request pool drained after Telegram pool timeout"), world.get(&this, "name").await?])).await?;
}
Ok(Flow::Next)
}).await;
        match leave_async(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._spawn_polling_recovery`
fn telegram_adapter_spawn_polling_recovery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let loop_ = locals.take("loop");
        let coro = locals.take("coro");
        world
            .set(
                &this,
                "_polling_error_task",
                world
                    .call(&loop_, "create_task", Args::new([coro.clone()]))
                    .await?,
            )
            .await?;
        world
            .call(
                &world.get(&this, "_background_tasks").await?,
                "add",
                Args::new([world.get(&this, "_polling_error_task").await?]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_polling_error_task").await?,
                "add_done_callback",
                Args::new([world.get(&this, "_background_tasks.discard").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._delete_webhook_best_effort`
fn telegram_adapter_delete_webhook_best_effort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let require_success = locals.take("require_success");
        if !(world.is_true(&world.get(&this, "_bot").await?).await?) {
            return Ok(Val::Bool(false));
        }
        let delete_webhook = call(
            world,
            "builtins:getattr",
            Args::new([
                world.get(&this, "_bot").await?,
                text("delete_webhook"),
                Val::None,
            ]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([delete_webhook.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:_await_with_thread_deadline",
                        Args::new([world
                            .call(
                                &delete_webhook,
                                "__call__",
                                Args::default().with("drop_pending_updates", Val::Bool(false)),
                            )
                            .await?])
                        .with(
                            "timeout",
                            world
                                .look_up(
                                    "plugins.platforms.telegram.adapter:_UPDATER_START_TIMEOUT",
                                )
                                .await?,
                        ),
                    )
                    .await?,
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let err = Val::from(error_2.clone());
                done_1 = block(async {
if !(world.is_true(&world.call(&this, "_looks_like_network_error", Args::new([err.clone()])).await?).await?) {
return Err(error_2.clone());
}
if world.is_true(&require_success).await? {
return Err(raised_from(world, &call(world, "builtins:OSError", Args::new([text("Telegram deleteWebhook did not complete during initial connect")])).await?, &err).await);
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] deleteWebhook failed with a recoverable network error; continuing to polling so getUpdates/retry can recover: %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([err.clone()])).await?])).await?;
world.set(&this, "_send_path_degraded", Val::Bool(true)).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._await_cold_start_readiness`
fn telegram_adapter_await_cold_start_readiness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let progress = locals.take("progress");
        let strict_error_event = locals.take("strict_error_event");
        let strict_error = locals.take("strict_error");
        let progress_wait = call(
            world,
            "asyncio:ensure_future",
            Args::new([world.call(&progress, "wait", Args::default()).await?]),
        )
        .await?;
        let error_wait = call(
            world,
            "asyncio:ensure_future",
            Args::new([world
                .call(&strict_error_event, "wait", Args::default())
                .await?]),
        )
        .await?;
        let mut done_1 = block(async {
world.wait(call(world, "plugins.platforms.telegram.adapter:_await_with_thread_deadline", Args::new([call(world, "asyncio:wait", Args::new([set(world, vec![progress_wait.clone(), error_wait.clone()]).await?]).with("return_when", world.look_up("asyncio:FIRST_COMPLETED").await?)).await?]).with("timeout", world.look_up("plugins.platforms.telegram.adapter:_INITIAL_POLLING_PROGRESS_TIMEOUT").await?)).await?).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:TimeoutError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
return Err(raised_from(world, &call(world, "builtins:OSError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("Telegram getUpdates made no progress within ");
shown_3 += &shown(world, &world.look_up("plugins.platforms.telegram.adapter:_INITIAL_POLLING_PROGRESS_TIMEOUT").await?, ' ', ".0f").await?;
shown_3.push_str("s during initial connect — failing startup so the gateway retries with a fresh adapter (#67498)");
Val::from(shown_3) }])).await?, &exc).await);
}).await;
            }
        }
        let end_4 = block(async {
            let mut each_5 = Each::of(
                world,
                &Val::tuple([progress_wait.clone(), error_wait.clone()]),
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let fut = thing_6;
                if !(world
                    .is_true(&world.call(&fut, "done", Args::default()).await?)
                    .await?)
                {
                    world.call(&fut, "cancel", Args::default()).await?;
                }
            }
            world
                .wait(
                    call(
                        world,
                        "asyncio:gather",
                        Args::new([progress_wait.clone(), error_wait.clone()])
                            .with("return_exceptions", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&strict_error).await?
            && !(world
                .is_true(&world.call(&progress, "is_set", Args::default()).await?)
                .await?)
        {
            return Err(raised_from(world, &call(world, "builtins:OSError", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("Telegram polling errored before first getUpdates success during initial connect: ");
shown_7 += &shown(world, &call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([item(world, &strict_error, &Val::Int(0)).await?])).await?, ' ', "").await?;
Val::from(shown_7) }])).await?, &item(world, &strict_error, &Val::Int(0)).await?).await);
        }
        if !(world
            .is_true(&world.call(&progress, "is_set", Args::default()).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OSError",
                    Args::new([text(
                        "Telegram getUpdates did not become ready during initial connect",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_resilient`
fn telegram_adapter_start_polling_resilient(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let drop_pending_updates = locals.take("drop_pending_updates");
        let error_callback = locals.shared("error_callback");
        let require_progress = locals.take("require_progress");
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
        {
            return Ok(Val::Bool(false));
        }
        if !(world.is_true(&world.get(&this, "_app").await?).await?
            && world
                .is_true(&world.get(&this, "_app.updater").await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Telegram application/updater not initialized")]),
                )
                .await?,
            )
            .await);
        }
        let strict_error = Shared::of(list(vec![]));
        let strict_error_event = Shared::of(call(world, "asyncio:Event", Args::default()).await?);
        let strict_gate_open = Shared::of(Val::Bool(true));
        let mut effective_callback = error_callback.get();
        if world.is_true(&require_progress).await? {
            let loop_ = Shared::of(call(world, "asyncio:get_running_loop", Args::default()).await?);
            let strict_error_callback = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_resilient.<locals>._strict_error_callback", &[], telegram_adapter_start_polling_resilient_strict_error_callback, vec![Param { name: "error", kind: "", default: None }], &[("error_callback", &error_callback), ("loop", &loop_), ("strict_error", &strict_error), ("strict_error_event", &strict_error_event), ("strict_gate_open", &strict_gate_open)]);
            effective_callback = strict_error_callback.clone();
        }
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &world
                    .wait(
                        world
                            .call(
                                &this,
                                "_start_polling_once",
                                Args::new([world.get(&this, "_app").await?])
                                    .with("drop_pending_updates", drop_pending_updates.clone())
                                    .with("error_callback", effective_callback.clone())
                                    .with("abandon_app_on_timeout", require_progress.clone())
                                    .with(
                                        "schedule_verifier",
                                        Val::Bool(!world.is_true(&require_progress).await?),
                                    ),
                            )
                            .await?,
                    )
                    .await?,
            )
            .await?;
            let _generation = part_2;
            let progress = part_3;
            if world.is_true(&require_progress).await? {
                world
                    .wait(
                        world
                            .call(
                                &this,
                                "_await_cold_start_readiness",
                                Args::new([
                                    progress.clone(),
                                    strict_error_event.get(),
                                    strict_error.get(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                strict_gate_open.set(Val::Bool(false));
                world
                    .set(&this, "_polling_error_callback_ref", error_callback.get())
                    .await?;
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world
                    .look_up("plugins.platforms.telegram.adapter:_PollingLifecycleAbort")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            } else if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let err = Val::from(error_4.clone());
                done_1 = block(async {
if world.is_true(&world.get(&this, "_teardown_started").await?).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
if world.is_true(&require_progress).await? {
return Err(error_4.clone());
}
if world.is_true(&world.call(&this, "_looks_like_polling_conflict", Args::new([err.clone()])).await?).await? {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Telegram polling bootstrap conflict; gateway stays alive while conflict retry runs: %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([err.clone()])).await?])).await?;
world.call(&this, "_spawn_polling_recovery", Args::new([call(world, "asyncio:get_running_loop", Args::default()).await?, world.call(&this, "_handle_polling_conflict", Args::new([err.clone()])).await?])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
if world.is_true(&world.call(&this, "_looks_like_network_error", Args::new([err.clone()])).await?).await? {
world.call(&this, "_schedule_polling_recovery", Args::new([err.clone()]).with("reason", text("polling bootstrap"))).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
return Err(error_4.clone());
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_resilient.<locals>._strict_error_callback`
fn telegram_adapter_start_polling_resilient_strict_error_callback(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let error_callback = locals.shared("error_callback");
        let loop_ = locals.shared("loop");
        let strict_error = locals.shared("strict_error");
        let strict_error_event = locals.shared("strict_error_event");
        let strict_gate_open = locals.shared("strict_gate_open");
        if !world.is_true(&strict_gate_open.get()).await? {
            if !error_callback.get().is_none() {
                world
                    .call(
                        &error_callback.get(),
                        "__call__",
                        Args::new([error.clone()]),
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        if !world.is_true(&strict_error.get()).await? {
            world
                .call(&strict_error.get(), "append", Args::new([error.clone()]))
                .await?;
        }
        world
            .call(
                &loop_.get(),
                "call_soon_threadsafe",
                Args::new([world.get(&strict_error_event.get(), "set").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._stop_updater_or_go_fatal`
fn telegram_adapter_stop_updater_or_go_fatal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let app = locals.take("app");
        let what = locals.take("what");
        let skip_read_receipt_cleanup = locals.take("skip_read_receipt_cleanup");
        let mut done_1 = block(async {
if world.is_true(&app).await? && world.is_true(&world.get(&app, "updater").await?).await? && world.is_true(&world.get(&app, "updater.running").await?).await? {
if world.is_true(&skip_read_receipt_cleanup).await? {
if !call(world, "builtins:getattr", Args::new([world.get(&app, "updater").await?, text("_Updater__polling_cleanup_cb"), Val::None])).await?.is_none() {
let new_2 = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._stop_updater_or_go_fatal.<locals>.<lambda>", &[], telegram_adapter_stop_updater_or_go_fatal_lambda, vec![], &[]);
world.set(&world.get(&app, "updater").await?, "_Updater__polling_cleanup_cb", new_2).await?;
}
}
let mut done_3 = block(async {
world.wait(call(world, "plugins.platforms.telegram.adapter:_await_with_thread_deadline", Args::new([world.call(&world.get(&app, "updater").await?, "stop", Args::default()).await?]).with("timeout", world.look_up("plugins.platforms.telegram.adapter:_UPDATER_STOP_TIMEOUT").await?)).await?).await?;
Ok(Flow::Next)
}).await;
if let Err(error_4) = &done_3 {
let error_4 = error_4.clone();
if takes(world, &error_4, &world.name("builtins:TimeoutError")?).await? {
done_3 = block(async {
let message = { let mut shown_5 = String::new();
shown_5.push_str("Telegram updater.stop() did not finish before the ");
shown_5 += &shown(world, &what, ' ', "").await?;
shown_5.push_str(" deadline; rebuilding the adapter instead of reusing an Updater whose lifecycle lock may still be held.");
Val::from(shown_5) };
world.wait(world.call(&this, "_go_fatal_network", Args::new([message.clone(), text("[%s] %s (likely CLOSE-WAIT socket)"), world.get(&this, "name").await?, message.clone()])).await?).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
}
}
match done_3? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
Ok(Flow::Next)
}).await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._stop_updater_or_go_fatal.<locals>.<lambda>`
fn telegram_adapter_stop_updater_or_go_fatal_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "asyncio:sleep", Args::new([Val::Int(0)])).await?)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._handle_polling_network_error`
fn telegram_adapter_handle_polling_network_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let error = locals.take("error");
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
            || world
                .is_true(&world.get(&this, "has_fatal_error").await?)
                .await?
        {
            return Ok(Val::None);
        }
        let mut message = Val::None;
        if world
            .is_instance(
                &error,
                &world
                    .look_up("plugins.platforms.telegram.adapter:_PollingStallError")
                    .await?,
            )
            .await?
        {
            message = {
                let mut shown_1 = String::new();
                shown_1.push_str("Telegram polling stall confirmed (");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "plugins.platforms.telegram.adapter:_redact_telegram_error_text",
                        Args::new([error.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("); rebuilding the adapter instead of reusing a wedged Updater/dispatcher in place.");
                Val::from(shown_1)
            };
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_go_fatal_network",
                            Args::new([
                                message.clone(),
                                text("[%s] %s (rebuilding adapter via supervisor)"),
                                world.get(&this, "name").await?,
                                message.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        let max_network_retries = Val::Int(10);
        let base_delay = Val::Int(5);
        let max_delay = Val::Int(60);
        let own_2 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_2, "_polling_network_error_count").await?,
            &Val::Int(1),
        )
        .await?;
        world
            .set(&own_2, "_polling_network_error_count", new)
            .await?;
        world
            .set(&this, "_send_path_degraded", Val::Bool(true))
            .await?;
        let attempt = world.get(&this, "_polling_network_error_count").await?;
        if ordered(
            world,
            &attempt,
            &max_network_retries,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            message = {
                let mut shown_3 = String::new();
                shown_3.push_str("Telegram polling could not reconnect after ");
                shown_3 += &shown(world, &max_network_retries, ' ', "d").await?;
                shown_3.push_str(" network error retries. Escalating to gateway recovery.");
                Val::from(shown_3)
            };
            world.wait(world.call(&this, "_go_fatal_network", Args::new([message.clone(), text("[%s] %s Last error: %s"), world.get(&this, "name").await?, message.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([error.clone(), world.get(&this, "_ptb_proxy_url").await?])).await?])).await?).await?;
            return Ok(Val::None);
        }
        let delay = call(
            world,
            "builtins:min",
            Args::new([
                op(
                    world,
                    Op::Mul,
                    &base_delay,
                    &op(
                        world,
                        Op::Pow,
                        &Val::Int(2),
                        &op(world, Op::Sub, &attempt, &Val::Int(1)).await?,
                    )
                    .await?,
                )
                .await?,
                max_delay.clone(),
            ]),
        )
        .await?;
        world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Telegram network error (attempt %d/%d), reconnecting in %ds. Error: %s"), world.get(&this, "name").await?, attempt.clone(), max_network_retries.clone(), delay.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([error.clone(), world.get(&this, "_ptb_proxy_url").await?])).await?])).await?;
        world
            .wait(call(world, "asyncio:sleep", Args::new([delay.clone()])).await?)
            .await?;
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
        {
            return Ok(Val::None);
        }
        let app = world.get(&this, "_app").await?;
        if !(world
            .is_true(
                &world
                    .wait(
                        world
                            .call(
                                &this,
                                "_stop_updater_or_go_fatal",
                                Args::new([app.clone(), text("network-recovery")])
                                    .with("skip_read_receipt_cleanup", Val::Bool(true)),
                            )
                            .await?,
                    )
                    .await?,
            )
            .await?)
            || world
                .is_true(&world.get(&this, "_teardown_started").await?)
                .await?
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "_looks_like_pool_timeout",
                        Args::new([error.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_drain_general_connections_after_pool_timeout",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
        }
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
        {
            return Ok(Val::None);
        }
        world
            .wait(
                world
                    .call(&this, "_drain_polling_connections", Args::default())
                    .await?,
            )
            .await?;
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
        {
            return Ok(Val::None);
        }
        let mut done_4 = block(async {
if !world.is_true(&app).await? {
return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([text("Telegram application was torn down during reconnect")])).await?).await);
}
world.wait(world.call(&this, "_start_polling_once", Args::new([app.clone()]).with("drop_pending_updates", Val::Bool(false)).with("error_callback", world.get(&this, "_polling_error_callback_ref").await?)).await?).await?;
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[%s] Telegram polling restarted after network error (attempt %d); health pending getUpdates progress"), world.get(&this, "name").await?, attempt.clone()])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &world
                    .look_up("plugins.platforms.telegram.adapter:_PollingLifecycleAbort")
                    .await?,
            )
            .await?
            {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let retry_err = Val::from(error_5.clone());
                done_4 = block(async {
if world.is_true(&world.get(&this, "_teardown_started").await?).await? {
return Ok(Flow::Return(Val::None));
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Telegram polling reconnect failed: %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([retry_err.clone(), world.get(&this, "_ptb_proxy_url").await?])).await?])).await?;
if !(world.is_true(&world.get(&this, "has_fatal_error").await?).await?) && !(world.is_true(&world.get(&this, "_teardown_started").await?).await?) {
let task = call(world, "asyncio:ensure_future", Args::new([world.call(&this, "_handle_polling_network_error", Args::new([retry_err.clone()])).await?])).await?;
world.call(&world.get(&this, "_background_tasks").await?, "add", Args::new([task.clone()])).await?;
world.call(&task, "add_done_callback", Args::new([world.get(&this, "_background_tasks.discard").await?])).await?;
world.set(&this, "_polling_error_task", task.clone()).await?;
}
Ok(Flow::Next)
}).await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._check_ingress_dispatch_stall`
fn telegram_adapter_check_ingress_dispatch_stall(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "_webhook_mode").await?)
            .await?
            || world
                .is_true(&world.get(&this, "_teardown_started").await?)
                .await?
            || world
                .is_true(&world.get(&this, "has_fatal_error").await?)
                .await?
            || world
                .is_true(
                    &world
                        .call(&this, "_recovery_in_flight", Args::default())
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let received = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_updates_received_total"), Val::Int(0)]),
        )
        .await?;
        let dispatched = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_updates_dispatched_total"), Val::Int(0)]),
        )
        .await?;
        if (ordered(world, &received, &dispatched, std::cmp::Ordering::is_le).await?)
            || (!equal(
                world,
                &dispatched,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), text("_ingress_dispatched_seen"), Val::Int(0)]),
                )
                .await?,
            )
            .await?)
        {
            world
                .set(&this, "_ingress_dispatched_seen", dispatched.clone())
                .await?;
            world
                .set(&this, "_ingress_stalled_heartbeats", Val::Int(0))
                .await?;
            return Ok(Val::None);
        }
        let stalled = call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                text("_ingress_stalled_heartbeats"),
                Val::Int(0),
            ]),
        )
        .await?;
        if ordered(
            world,
            &stalled,
            &world
                .look_up("plugins.platforms.telegram.adapter:_INGRESS_DISPATCH_STALL_HEARTBEATS")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Ok(Val::None);
        }
        world
            .set(
                &this,
                "_ingress_stalled_heartbeats",
                op(world, Op::Add, &stalled, &Val::Int(1)).await?,
            )
            .await?;
        if ordered(
            world,
            &op(world, Op::Add, &stalled, &Val::Int(1)).await?,
            &world
                .look_up("plugins.platforms.telegram.adapter:_INGRESS_DISPATCH_STALL_HEARTBEATS")
                .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let generation = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_polling_generation"), Val::Int(0)]),
        )
        .await?;
        world.call(&this, "_schedule_polling_recovery", Args::new([call(world, "plugins.platforms.telegram.adapter:_PollingStallError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("ingress healthy but deaf: PTB dispatcher made no progress for ");
shown_1 += &shown(world, &world.look_up("plugins.platforms.telegram.adapter:_INGRESS_DISPATCH_STALL_HEARTBEATS").await?, ' ', "").await?;
shown_1.push_str(" heartbeats with ");
shown_1 += &shown(world, &op(world, Op::Sub, &received, &dispatched).await?, ' ', "").await?;
shown_1.push_str(" update(s) fetched but not dispatched (");
shown_1 += &shown(world, &received, ' ', "").await?;
shown_1.push_str(" received, ");
shown_1 += &shown(world, &dispatched, ' ', "").await?;
shown_1.push_str(" dispatched, generation ");
shown_1 += &shown(world, &generation, ' ', "").await?;
shown_1.push_str(")");
Val::from(shown_1) }])).await?]).with("reason", text("ingress dispatch stall watchdog"))).await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._check_polling_stall`
fn telegram_adapter_check_polling_stall(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "_webhook_mode").await?)
            .await?
            || world
                .is_true(&world.get(&this, "_teardown_started").await?)
                .await?
            || world
                .is_true(&world.get(&this, "has_fatal_error").await?)
                .await?
            || world
                .is_true(
                    &world
                        .call(&this, "_recovery_in_flight", Args::default())
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let now = call(world, "time:monotonic", Args::default()).await?;
        let last_progress = call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                text("_polling_last_progress_monotonic"),
                Val::None,
            ]),
        )
        .await?;
        let generation_started = call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                text("_polling_generation_started_monotonic"),
                Val::None,
            ]),
        )
        .await?;
        let mut stalled_for = Val::None;
        if !last_progress.is_none() {
            stalled_for = op(world, Op::Sub, &now, &last_progress).await?;
        } else if !generation_started.is_none() {
            stalled_for = op(world, Op::Sub, &now, &generation_started).await?;
        } else {
            return Ok(Val::None);
        }
        if ordered(
            world,
            &stalled_for,
            &world
                .look_up("plugins.platforms.telegram.adapter:_POLLING_STALL_TIMEOUT")
                .await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &this,
                "_schedule_polling_recovery",
                Args::new([call(
                    world,
                    "plugins.platforms.telegram.adapter:_PollingStallError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("getUpdates made no progress for ");
                        shown_1 += &shown(world, &stalled_for, ' ', ".0f").await?;
                        shown_1.push_str("s (generation ");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([this.clone(), text("_polling_generation"), Val::Int(0)]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str("; polling stall watchdog)");
                        Val::from(shown_1)
                    }]),
                )
                .await?])
                .with("reason", text("polling stall watchdog")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._verify_polling_after_reconnect`
fn telegram_adapter_verify_polling_after_reconnect(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut generation = locals.take("generation");
        let mut progress = locals.take("progress");
        let probe_timeout = Val::Int(10);
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
        {
            return Ok(Val::None);
        }
        if generation.is_none() {
            generation = world.get(&this, "_polling_generation").await?;
        }
        if progress.is_none() {
            progress = world.get(&this, "_polling_progress_event").await?;
        }
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.look_up("asyncio:TimeoutError").await?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .wait(
                    call(
                        world,
                        "asyncio:wait_for",
                        Args::new([world.call(&progress, "wait", Args::default()).await?]).with(
                            "timeout",
                            world
                                .look_up(
                                    "plugins.platforms.telegram.adapter:_POLLING_PROGRESS_TIMEOUT",
                                )
                                .await?,
                        ),
                    )
                    .await?,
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
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "_verifier_stale",
                        Args::new([generation.clone(), progress.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let app = world.get(&this, "_app").await?;
        if !(world.is_true(&app).await?
            && world.is_true(&world.get(&app, "updater").await?).await?
            && world
                .is_true(&world.get(&app, "updater.running").await?)
                .await?)
        {
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("[%s] Updater made no getUpdates progress and is not running"),
                        world.get(&this, "name").await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &this,
                    "_schedule_polling_recovery",
                    Args::new([call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("Updater not running after polling progress deadline")]),
                    )
                    .await?])
                    .with(
                        "reason",
                        text("polling progress verifier: updater not running"),
                    ),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
            world
                .wait(
                    call(
                        world,
                        "asyncio:wait_for",
                        Args::new([
                            world
                                .call(&world.get(&app, "bot").await?, "get_me", Args::default())
                                .await?,
                            probe_timeout.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let probe_err = Val::from(error_4.clone());
                done_3 = block(async {
if world.is_true(&world.call(&this, "_verifier_stale", Args::new([generation.clone(), progress.clone()])).await?).await? {
return Ok(Flow::Return(Val::None));
}
if !(world.is_true(&world.call(&this, "_looks_like_network_error", Args::new([probe_err.clone()])).await?).await?) {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Polling progress verifier hit a non-connectivity error (not retrying): %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([probe_err.clone()])).await?])).await?;
return Ok(Flow::Return(Val::None));
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Polling progress verifier connectivity probe failed: %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([probe_err.clone()])).await?])).await?;
world.call(&this, "_schedule_polling_recovery", Args::new([probe_err.clone()]).with("reason", text("polling progress verifier connectivity failure"))).await?;
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "_verifier_stale",
                        Args::new([generation.clone(), progress.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &this,
                "_schedule_polling_recovery",
                Args::new([call(
                    world,
                    "plugins.platforms.telegram.adapter:_PollingStallError",
                    Args::new([text("getUpdates made no progress before verifier deadline")]),
                )
                .await?])
                .with(
                    "reason",
                    text("polling progress verifier: general path healthy but getUpdates stalled"),
                ),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._handle_polling_conflict`
fn telegram_adapter_handle_polling_conflict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let error = locals.take("error");
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
        {
            return Ok(Val::None);
        }
        if world
            .is_true(&world.get(&this, "has_fatal_error").await?)
            .await?
            && (equal(
                world,
                &world.get(&this, "fatal_error_code").await?,
                &text("telegram_polling_conflict"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "_polling_conflict_count").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "_polling_conflict_count", new).await?;
        let [part_2, part_3] = unpack(world, &Val::tuple([Val::None, Val::Float(0.0)])).await?;
        world
            .set(&this, "_polling_conflict_quiet_since", part_2)
            .await?;
        world
            .set(&this, "_polling_conflict_quiet_banked", part_3)
            .await?;
        let max_conflict_retries = Val::Int(5);
        let retry_delay = op(
            world,
            Op::Add,
            &Val::Int(10),
            &op(
                world,
                Op::Mul,
                &world.get(&this, "_polling_conflict_count").await?,
                &Val::Int(10),
            )
            .await?,
        )
        .await?;
        if ordered(
            world,
            &world.get(&this, "_polling_conflict_count").await?,
            &max_conflict_retries,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Telegram polling conflict (%d/%d) — previous session still held open on Telegram's servers. Waiting %ds for it to expire. Error: %s"), world.get(&this, "name").await?, world.get(&this, "_polling_conflict_count").await?, max_conflict_retries.clone(), retry_delay.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([error.clone()])).await?])).await?;
            if !(world
                .is_true(
                    &world
                        .wait(
                            world
                                .call(
                                    &this,
                                    "_stop_updater_or_go_fatal",
                                    Args::new([
                                        world.get(&this, "_app").await?,
                                        text("conflict-retry"),
                                    ]),
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Val::None);
            }
            world
                .wait(call(world, "asyncio:sleep", Args::new([retry_delay.clone()])).await?)
                .await?;
            if world
                .is_true(&world.get(&this, "_teardown_started").await?)
                .await?
            {
                return Ok(Val::None);
            }
            world
                .wait(
                    world
                        .call(&this, "_drain_polling_connections", Args::default())
                        .await?,
                )
                .await?;
            if world
                .is_true(&world.get(&this, "_teardown_started").await?)
                .await?
            {
                return Ok(Val::None);
            }
            let app = world.get(&this, "_app").await?;
            if !world.is_true(&app).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text(
                            "Telegram application was torn down during conflict reconnect",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            let mut done_4 = block(async {
world.wait(world.call(&this, "_start_polling_once", Args::new([app.clone()]).with("drop_pending_updates", Val::Bool(false)).with("error_callback", world.get(&this, "_polling_error_callback_ref").await?)).await?).await?;
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[%s] Telegram polling restarted after conflict retry %d/%d; health pending getUpdates progress"), world.get(&this, "name").await?, world.get(&this, "_polling_conflict_count").await?, max_conflict_retries.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &world
                        .look_up("plugins.platforms.telegram.adapter:_PollingLifecycleAbort")
                        .await?,
                )
                .await?
                {
                    done_4 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                } else if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    let retry_err = Val::from(error_5.clone());
                    done_4 = block(async {
if world.is_true(&world.get(&this, "_teardown_started").await?).await? {
return Ok(Flow::Return(Val::None));
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Telegram polling retry %d/%d failed: %s. Scheduling next attempt."), world.get(&this, "name").await?, world.get(&this, "_polling_conflict_count").await?, max_conflict_retries.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([retry_err.clone(), world.get(&this, "_ptb_proxy_url").await?])).await?])).await?;
if (ordered(world, &world.get(&this, "_polling_conflict_count").await?, &max_conflict_retries, std::cmp::Ordering::is_lt).await?) && !(world.is_true(&world.get(&this, "_teardown_started").await?).await?) {
world.call(&this, "_restart_polling_in_task", Args::new([world.call(&this, "_handle_polling_conflict", Args::new([retry_err.clone()])).await?])).await?;
return Ok(Flow::Return(Val::None));
}
Ok(Flow::Next)
}).await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
        {
            return Ok(Val::None);
        }
        let message = {
            let mut shown_6 = String::new();
            shown_6.push_str("Telegram polling could not recover after ");
            shown_6 += &shown(world, &max_conflict_retries, ' ', "").await?;
            shown_6.push_str(" retries (");
            shown_6 += &shown(
                world,
                &call(
                    world,
                    "builtins:sum",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:range",
                                Args::new([
                                    Val::Int(1),
                                    op(world, Op::Add, &max_conflict_retries, &Val::Int(1)).await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let i = thing_9;
                            all_7.push(
                                op(
                                    world,
                                    Op::Add,
                                    &Val::Int(10),
                                    &op(world, Op::Mul, &i, &Val::Int(10)).await?,
                                )
                                .await?,
                            );
                        }
                        all_7
                    })]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_6.push_str("s total wait). The previous gateway session is still held open on Telegram's servers, or another process is using the same bot token. Retrying in the background; it reconnects automatically once the competing getUpdates session expires. If it never recovers, check for another Hermes or OpenClaw instance using this token.");
            Val::from(shown_6)
        };
        world
            .call(
                &world
                    .look_up("plugins.platforms.telegram.adapter:logger")
                    .await?,
                "error",
                Args::new([
                    text("[%s] %s Original error: %s"),
                    world.get(&this, "name").await?,
                    message.clone(),
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:_redact_telegram_error_text",
                        Args::new([error.clone(), world.get(&this, "_ptb_proxy_url").await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        let already_fatal = {
            let first_10 = world.get(&this, "has_fatal_error").await?;
            if world.is_true(&first_10).await? {
                Val::Bool(
                    equal(
                        world,
                        &world.get(&this, "fatal_error_code").await?,
                        &text("telegram_polling_conflict"),
                    )
                    .await?,
                )
            } else {
                first_10
            }
        };
        world
            .call(
                &this,
                "_set_fatal_error",
                Args::new([text("telegram_polling_conflict"), message.clone()])
                    .with("retryable", Val::Bool(true)),
            )
            .await?;
        let mut done_11 = block(async {
            if world.is_true(&world.get(&this, "_app").await?).await?
                && world
                    .is_true(&world.get(&this, "_app.updater").await?)
                    .await?
            {
                world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:_await_with_thread_deadline",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_app.updater").await?,
                                    "stop",
                                    Args::default(),
                                )
                                .await?])
                            .with(
                                "timeout",
                                world
                                    .look_up(
                                        "plugins.platforms.telegram.adapter:_UPDATER_STOP_TIMEOUT",
                                    )
                                    .await?,
                            ),
                        )
                        .await?,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_11 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:TimeoutError")?).await? {
                done_11 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] updater.stop() timed out after exhausting conflict retries (likely CLOSE-WAIT socket); proceeding to fatal notify"), world.get(&this, "name").await?])).await?;
Ok(Flow::Next)
}).await;
            } else if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                let stop_error = Val::from(error_12.clone());
                done_11 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Failed stopping Telegram updater after exhausting conflict retries: %s"), world.get(&this, "name").await?, stop_error.clone()]).with("exc_info", error_12.clone())).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_11? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&already_fatal).await? {
            world
                .wait(
                    world
                        .call(&this, "_handoff_polling_fatal_error", Args::default())
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._create_dm_topic`
fn telegram_adapter_create_dm_topic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let name = locals.take("name");
        let icon_color = locals.take("icon_color");
        let icon_custom_emoji_id = locals.take("icon_custom_emoji_id");
        if !(world.is_true(&world.get(&this, "_bot").await?).await?) {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let kwargs = {
                let new_2 = NewDict::default();
                new_2.put(text("chat_id"), chat_id.clone());
                new_2.put(text("name"), name.clone());
                new_2.done()
            };
            if !icon_color.is_none() {
                put_item(world, &kwargs, &text("icon_color"), icon_color.clone()).await?;
            }
            if world.is_true(&icon_custom_emoji_id).await? {
                put_item(
                    world,
                    &kwargs,
                    &text("icon_custom_emoji_id"),
                    icon_custom_emoji_id.clone(),
                )
                .await?;
            }
            let topic = world
                .wait(
                    world
                        .call(
                            &world.get(&this, "_bot").await?,
                            "create_forum_topic",
                            Args::default().all_named(&kwargs, world).await?,
                        )
                        .await?,
                )
                .await?;
            let thread_id = world.get(&topic, "message_thread_id").await?;
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[%s] Created DM topic '%s' in chat %s -> thread_id=%s"),
                        world.get(&this, "name").await?,
                        name.clone(),
                        chat_id.clone(),
                        thread_id.clone(),
                    ]),
                )
                .await?;
            return Ok(Flow::Return(thread_id.clone()));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_1 = block(async {
let error_text = world.call(&call(world, "builtins:str", Args::new([e.clone()])).await?, "lower", Args::default()).await?;
if (contains(world, &error_text, &text("topic_name_duplicate")).await?) || (contains(world, &error_text, &text("already")).await?) {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[%s] DM topic '%s' already exists in chat %s (will be mapped from incoming messages)"), world.get(&this, "name").await?, name.clone(), chat_id.clone()])).await?;
} else if (contains(world, &error_text, &text("not a forum")).await?) || (contains(world, &error_text, &text("forums_disabled")).await?) {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Cannot create DM topic '%s' in chat %s: Threaded Mode is not enabled. The bot owner must open the BotFather Mini App (search 'botfather' in Telegram, tap Open on the search result) -> My bots -> this bot -> Bot Settings -> Threads Settings -> enable Threaded Mode. This cannot be enabled from the DM chat, nor from the BotFather /mybots text menu."), world.get(&this, "name").await?, name.clone(), chat_id.clone()])).await?;
}
else {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Failed to create DM topic '%s' in chat %s: %s"), world.get(&this, "name").await?, name.clone(), chat_id.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?])).await?;
}
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.rename_dm_topic`
fn telegram_adapter_rename_dm_topic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let name = locals.take("name");
        if !(world.is_true(&world.get(&this, "_bot").await?).await?) {
            return Ok(Val::None);
        }
        let mut chat_id_arg = Val::None;
        let mut done_1 = block(async {
            chat_id_arg = call(world, "builtins:int", Args::new([chat_id.clone()])).await?;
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
                    chat_id_arg = chat_id.clone();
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
        world
            .wait(
                world
                    .call(
                        &world.get(&this, "_bot").await?,
                        "edit_forum_topic",
                        Args::default()
                            .with("chat_id", chat_id_arg.clone())
                            .with(
                                "message_thread_id",
                                call(world, "builtins:int", Args::new([thread_id.clone()])).await?,
                            )
                            .with("name", name.clone()),
                    )
                    .await?,
            )
            .await?;
        world
            .call(
                &world
                    .look_up("plugins.platforms.telegram.adapter:logger")
                    .await?,
                "info",
                Args::new([
                    text("[%s] Renamed DM topic in chat %s thread_id=%s -> '%s'"),
                    world.get(&this, "name").await?,
                    chat_id.clone(),
                    thread_id.clone(),
                    name.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._persist_dm_topic_thread_id`
fn telegram_adapter_persist_dm_topic_thread_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let topic_name = locals.take("topic_name");
        let thread_id = locals.take("thread_id");
        let replace_existing = locals.take("replace_existing");
        let mut done_1 = block(async {
            let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
            let atomic_config_write = world
                .look_up("hermes_cli.config:atomic_config_write")
                .await?;
            let config_exists = world.look_up("hermes_cli.config:config_exists").await?;
            let read_user_config_raw = world
                .look_up("hermes_cli.config:read_user_config_raw")
                .await?;
            let config_path = op(
                world,
                Op::Div,
                &world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?,
                &text("config.yaml"),
            )
            .await?;
            if !(world
                .is_true(
                    &world
                        .call(&config_exists, "__call__", Args::new([config_path.clone()]))
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.adapter:logger")
                            .await?,
                        "warning",
                        Args::new([
                            text("[%s] Config file not found at %s, cannot persist thread_id"),
                            world.get(&this, "name").await?,
                            config_path.clone(),
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let config = world
                .call(
                    &read_user_config_raw,
                    "__call__",
                    Args::new([config_path.clone()]),
                )
                .await?;
            let dm_topics = world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &config,
                                            "setdefault",
                                            Args::new([
                                                text("platforms"),
                                                NewDict::default().done(),
                                            ]),
                                        )
                                        .await?,
                                    "setdefault",
                                    Args::new([text("telegram"), NewDict::default().done()]),
                                )
                                .await?,
                            "setdefault",
                            Args::new([text("extra"), NewDict::default().done()]),
                        )
                        .await?,
                    "setdefault",
                    Args::new([text("dm_topics"), list(vec![])]),
                )
                .await?;
            let mut changed = Val::Bool(false);
            let mut matching_chat_entry = Val::None;
            let mut each_2 = Each::of(world, &dm_topics).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let chat_entry = thing_3;
                let mut done_4 = block(async {
                    if !equal(
                        world,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([world
                                .call(
                                    &chat_entry,
                                    "get",
                                    Args::new([text("chat_id"), Val::Int(0)]),
                                )
                                .await?]),
                        )
                        .await?,
                        &call(world, "builtins:int", Args::new([chat_id.clone()])).await?,
                    )
                    .await?
                    {
                        return Ok(Flow::Continue);
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(
                        world,
                        &error_5,
                        &Val::tuple([
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        done_4 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                matching_chat_entry = chat_entry.clone();
                let topics = world
                    .call(
                        &chat_entry,
                        "setdefault",
                        Args::new([text("topics"), list(vec![])]),
                    )
                    .await?;
                let t = {
                    let mut found_6 = None;
                    let mut each_8 = Each::of(world, &topics).await?;
                    'search_7: while let Some(thing_9) = each_8.next(world).await? {
                        let t_2 = thing_9;
                        if !(equal(
                            world,
                            &world.call(&t_2, "get", Args::new([text("name")])).await?,
                            &topic_name,
                        )
                        .await?)
                        {
                            continue;
                        }
                        found_6 = Some(t_2.clone());
                        break 'search_7;
                    }
                    match found_6 {
                        Some(found_6) => found_6,
                        None => Val::None,
                    }
                };
                if t.is_none() {
                    world
                        .call(
                            &topics,
                            "append",
                            Args::new([{
                                let new_10 = NewDict::default();
                                new_10.put(text("name"), topic_name.clone());
                                new_10.put(text("thread_id"), thread_id.clone());
                                new_10.done()
                            }]),
                        )
                        .await?;
                    changed = Val::Bool(true);
                } else if (world.is_true(&replace_existing).await?
                    || !(world
                        .is_true(
                            &world
                                .call(&t, "get", Args::new([text("thread_id")]))
                                .await?,
                        )
                        .await?))
                    && (!equal(
                        world,
                        &world
                            .call(&t, "get", Args::new([text("thread_id")]))
                            .await?,
                        &thread_id,
                    )
                    .await?)
                {
                    put_item(world, &t, &text("thread_id"), thread_id.clone()).await?;
                    changed = Val::Bool(true);
                }
                break;
            }
            if matching_chat_entry.is_none() {
                world
                    .call(
                        &dm_topics,
                        "append",
                        Args::new([{
                            let new_11 = NewDict::default();
                            new_11.put(text("chat_id"), chat_id.clone());
                            new_11.put(
                                text("topics"),
                                list(vec![{
                                    let new_12 = NewDict::default();
                                    new_12.put(text("name"), topic_name.clone());
                                    new_12.put(text("thread_id"), thread_id.clone());
                                    new_12.done()
                                }]),
                            );
                            new_11.done()
                        }]),
                    )
                    .await?;
                changed = Val::Bool(true);
            }
            if world.is_true(&changed).await? {
                world
                    .call(
                        &atomic_config_write,
                        "__call__",
                        Args::new([config_path.clone(), config.clone()]),
                    )
                    .await?;
                world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.adapter:logger")
                            .await?,
                        "info",
                        Args::new([
                            text("[%s] Persisted thread_id=%s for topic '%s' in config.yaml"),
                            world.get(&this, "name").await?,
                            thread_id.clone(),
                            topic_name.clone(),
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_1 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_13.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("[%s] Failed to persist thread_id to config: %s"),
                                world.get(&this, "name").await?,
                                e.clone(),
                            ])
                            .with("exc_info", error_13.clone()),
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
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._setup_dm_topics`
fn telegram_adapter_setup_dm_topics(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_merge_saved_dm_topic_ids", Args::default())
            .await?;
        let mut topic_conf = Val::None;
        let mut topic_name = Val::None;
        let mut cache_key = Val::None;
        let mut existing_thread_id = Val::None;
        let mut thread_id = Val::None;
        let mut seed_err = Val::None;
        let mut each_1 = Each::of(world, &{
            let first_3 = world.get(&this, "_dm_topics_config").await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let chat_entry = thing_2;
            let chat_id = world
                .call(&chat_entry, "get", Args::new([text("chat_id")]))
                .await?;
            let topics = world
                .call(
                    &chat_entry,
                    "get",
                    Args::new([text("topics"), list(vec![])]),
                )
                .await?;
            if !world.is_true(&chat_id).await? || !world.is_true(&topics).await? {
                continue;
            }
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[%s] Setting up %d DM topic(s) for chat %s"),
                        world.get(&this, "name").await?,
                        call(world, "builtins:len", Args::new([topics.clone()])).await?,
                        chat_id.clone(),
                    ]),
                )
                .await?;
            let mut each_4 = Each::of(world, &topics).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                topic_conf = thing_5;
                topic_name = world
                    .call(&topic_conf, "get", Args::new([text("name")]))
                    .await?;
                if !world.is_true(&topic_name).await? {
                    continue;
                }
                cache_key = {
                    let mut shown_6 = String::new();
                    shown_6 += &shown(world, &chat_id, ' ', "").await?;
                    shown_6.push_str(":");
                    shown_6 += &shown(world, &topic_name, ' ', "").await?;
                    Val::from(shown_6)
                };
                existing_thread_id = {
                    let first_7 = world
                        .call(&topic_conf, "get", Args::new([text("thread_id")]))
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        world
                            .call(
                                &world.get(&this, "_dm_topics").await?,
                                "get",
                                Args::new([cache_key.clone()]),
                            )
                            .await?
                    }
                };
                if world.is_true(&existing_thread_id).await? {
                    let value_8 = call(
                        world,
                        "builtins:int",
                        Args::new([existing_thread_id.clone()]),
                    )
                    .await?;
                    let new_9 = value_8.clone();
                    put_item(
                        world,
                        &world.get(&this, "_dm_topics").await?,
                        &cache_key,
                        new_9,
                    )
                    .await?;
                    put_item(world, &topic_conf, &text("thread_id"), value_8.clone()).await?;
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "info",
                            Args::new([
                                text("[%s] DM topic loaded from config: %s -> thread_id=%s"),
                                world.get(&this, "name").await?,
                                cache_key.clone(),
                                existing_thread_id.clone(),
                            ]),
                        )
                        .await?;
                    continue;
                }
                thread_id = world.wait(world.call(&this, "_create_dm_topic", Args::default().with("chat_id", call(world, "plugins.platforms.telegram.adapter:normalize_telegram_chat_id", Args::new([chat_id.clone()])).await?).with("name", topic_name.clone()).with("icon_color", world.call(&topic_conf, "get", Args::new([text("icon_color")])).await?).with("icon_custom_emoji_id", world.call(&topic_conf, "get", Args::new([text("icon_custom_emoji_id")])).await?)).await?).await?;
                if !world.is_true(&thread_id).await? {
                    continue;
                }
                let value_10 = thread_id.clone();
                let new_11 = value_10.clone();
                put_item(
                    world,
                    &world.get(&this, "_dm_topics").await?,
                    &cache_key,
                    new_11,
                )
                .await?;
                put_item(world, &topic_conf, &text("thread_id"), value_10.clone()).await?;
                world
                    .call(
                        &this,
                        "_persist_dm_topic_thread_id",
                        Args::new([
                            call(world, "builtins:int", Args::new([chat_id.clone()])).await?,
                            topic_name.clone(),
                            thread_id.clone(),
                        ]),
                    )
                    .await?;
                let mut done_12 = block(async {
world.wait(call(world, "plugins.platforms.telegram.adapter:_await_with_thread_deadline", Args::new([world.call(&world.get(&this, "_bot").await?, "send_message", Args::default().with("chat_id", call(world, "plugins.platforms.telegram.adapter:normalize_telegram_chat_id", Args::new([chat_id.clone()])).await?).with("message_thread_id", thread_id.clone()).with("text", { let mut shown_13 = String::new();
shown_13.push_str("📌 ");
shown_13 += &shown(world, &topic_name, ' ', "").await?;
Val::from(shown_13) })).await?]).with("timeout", world.look_up("plugins.platforms.telegram.adapter:_TEXT_SEND_DEADLINE").await?).with("label", text("telegram-send")).with("dump_on_blocked_loop", Val::Bool(false))).await?).await?;
Ok(Flow::Next)
}).await;
                if let Err(error_14) = &done_12 {
                    let error_14 = error_14.clone();
                    if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                        seed_err = Val::from(error_14.clone());
                        done_12 = block(async {
                            world
                                .call(
                                    &world
                                        .look_up("plugins.platforms.telegram.adapter:logger")
                                        .await?,
                                    "debug",
                                    Args::new([
                                        text("[%s] Could not send seed message to topic '%s': %s"),
                                        world.get(&this, "name").await?,
                                        topic_name.clone(),
                                        seed_err.clone(),
                                    ]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_12? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._register_command_menu`
fn telegram_adapter_register_command_menu(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let botcommandscopeallprivatechats = world
            .look_up("telegram:BotCommandScopeAllPrivateChats")
            .await?;
        let botcommandscopeallgroupchats = world
            .look_up("telegram:BotCommandScopeAllGroupChats")
            .await?;
        let botcommandscopedefault = world.look_up("telegram:BotCommandScopeDefault").await?;
        let telegram_menu_commands = world
            .look_up("hermes_cli.commands_platforms:telegram_menu_commands")
            .await?;
        let telegram_menu_max_commands = world
            .look_up("hermes_cli.commands_platforms:telegram_menu_max_commands")
            .await?;
        if !(world.is_true(&world.get(&this, "_bot").await?).await?) {
            return Ok(Val::None);
        }
        let max_commands = world
            .call(&telegram_menu_max_commands, "__call__", Args::default())
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .wait(
                    call(
                        world,
                        "asyncio:to_thread",
                        Args::new([telegram_menu_commands.clone()])
                            .with("max_commands", max_commands.clone()),
                    )
                    .await?,
                )
                .await?,
        )
        .await?;
        let menu_commands = part_1;
        let hidden_count = part_2;
        let bot_commands = world
            .call(&this, "_bot_commands", Args::new([menu_commands.clone()]))
            .await?;
        let fingerprint = world
            .call(
                &this,
                "_menu_fingerprint",
                Args::new([menu_commands.clone()]),
            )
            .await?;
        if !equal(
            world,
            &fingerprint,
            &call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), text("_command_menu_fingerprint"), text("")]),
            )
            .await?,
        )
        .await?
        {
            world
                .call(
                    &world.get(&this, "_forum_command_registered").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .set(&this, "_command_menu_fingerprint", fingerprint.clone())
                .await?;
        }
        let mut scope_err = Val::None;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                botcommandscopedefault.clone(),
                botcommandscopeallprivatechats.clone(),
                botcommandscopeallgroupchats.clone(),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let scope_cls = thing_4;
            let scope_name = call(
                world,
                "builtins:getattr",
                Args::new([
                    scope_cls.clone(),
                    text("__name__"),
                    call(world, "builtins:str", Args::new([scope_cls.clone()])).await?,
                ]),
            )
            .await?;
            let mut done_5 = block(async {
                world
                    .wait(
                        world
                            .call(
                                &world.get(&this, "_bot").await?,
                                "set_my_commands",
                                Args::new([bot_commands.clone()]).with(
                                    "scope",
                                    world.call(&scope_cls, "__call__", Args::default()).await?,
                                ),
                            )
                            .await?,
                    )
                    .await?;
                world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.adapter:logger")
                            .await?,
                        "info",
                        Args::new([
                            text("[%s] set_my_commands OK for scope %s (%d cmds)"),
                            world.get(&this, "name").await?,
                            scope_name.clone(),
                            call(world, "builtins:len", Args::new([bot_commands.clone()])).await?,
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    scope_err = Val::from(error_6.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.telegram.adapter:logger")
                                    .await?,
                                "warning",
                                Args::new([
                                    text("[%s] set_my_commands FAILED for scope %s: %s"),
                                    world.get(&this, "name").await?,
                                    scope_name.clone(),
                                    scope_err.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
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
        }
        if world.is_true(&hidden_count).await? {
            world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[%s] Telegram menu: %d commands registered, %d hidden (over %d limit). Use /help <page> for the full list."), world.get(&this, "name").await?, call(world, "builtins:len", Args::new([menu_commands.clone()])).await?, hidden_count.clone(), max_commands.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._bot_commands`
fn telegram_adapter_bot_commands(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let menu_commands = locals.take("menu_commands");
        let botcommand = world.look_up("telegram:BotCommand").await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &menu_commands).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let desc = part_5;
                all_1.push(world.call(&botcommand, "__call__", Args::new([name.clone(), item(world, &call(world, "builtins:str", Args::new([{ let first_6 = desc.clone();
if world.is_true(&first_6).await? { first_6 } else { text("") } }])).await?, &slice(world, Val::None, world.look_up("plugins.platforms.telegram.adapter:_BOT_COMMAND_DESCRIPTION_LIMIT").await?, Val::None).await?).await?])).await?);
            }
            all_1
        }))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._menu_fingerprint`
fn telegram_adapter_menu_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let menu_commands = locals.take("menu_commands");
        let hashlib = world.look_up("hashlib").await?;
        let payload = call(
            world,
            "builtins:repr",
            Args::new([list(vec![
                call(
                    world,
                    "plugins.platforms.telegram.adapter:get_language",
                    Args::default(),
                )
                .await?,
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &menu_commands).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let row = thing_3;
                        all_1.push(call(world, "builtins:tuple", Args::new([row.clone()])).await?);
                    }
                    all_1
                }),
            ])]),
        )
        .await?;
        world
            .call(
                &world
                    .call(
                        &hashlib,
                        "sha256",
                        Args::new([world
                            .call(&payload, "encode", Args::new([text("utf-8")]))
                            .await?]),
                    )
                    .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._run_post_connect_housekeeping`
fn telegram_adapter_run_post_connect_housekeeping(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
let mut done_2 = block(async {
world.wait(world.call(&this, "_register_command_menu", Args::default()).await?).await?;
Ok(Flow::Next)
}).await;
if let Err(error_3) = &done_2 {
let error_3 = error_3.clone();
if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
let e = Val::from(error_3.clone());
done_2 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Could not register Telegram command menu: %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?]).with("exc_info", error_3.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
match done_2? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let scope_4 = call(world, "contextlib:suppress", Args::new([world.name("builtins:Exception")?])).await?;
enter(world, &scope_4).await?;
let done_5 = block(async {
world.wait(world.call(&this, "_set_status_indicator", Args::default().with("online", Val::Bool(true))).await?).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_4, done_5).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let mut done_6 = block(async {
world.wait(world.call(&this, "_setup_dm_topics", Args::default()).await?).await?;
Ok(Flow::Next)
}).await;
if let Err(error_7) = &done_6 {
let error_7 = error_7.clone();
if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
let topics_err = Val::from(error_7.clone());
done_6 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] DM topics setup failed (non-fatal): %s"), world.get(&this, "name").await?, topics_err.clone()]).with("exc_info", error_7.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
match done_6? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(
                world,
                &error_8,
                &world.look_up("asyncio:CancelledError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Err(error_8.clone());
                })
                .await;
            }
        }
        let end_9 = block(async {
            if is_same(
                &world.get(&this, "_post_connect_task").await?,
                &call(world, "asyncio:current_task", Args::default()).await?,
            ) {
                world.set(&this, "_post_connect_task", Val::None).await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_9 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._on_platform_update`
fn telegram_adapter_on_platform_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let update = locals.take("update");
        let admission = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_update_admission"), Val::None]),
        )
        .await?;
        if admission.is_none()
            || (world
                .call(&admission, "get", Args::default())
                .await?
                .is_none())
        {
            world
                .set(
                    &this,
                    "_updates_dispatched_total",
                    op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                this.clone(),
                                text("_updates_dispatched_total"),
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?;
        }
        let handler = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_platform_event_handler"), Val::None]),
        )
        .await?;
        if handler.is_none() {
            return Ok(Val::None);
        }
        let mut event = Val::None;
        let mut done_1 = block(async {
            let has_hook = world.look_up("hermes_cli.lifecycle:has_hook").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &has_hook,
                            "__call__",
                            Args::new([text("gateway_platform_event")]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            event = world
                .call(
                    &this,
                    "_normalize_platform_event",
                    Args::new([update.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(&this, "_fail_update_preparation", Args::default())
                        .await?;
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] gateway_platform_event normalize error"),
                                world.get(&this, "name").await?,
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        if event.is_none() {
            return Ok(Val::None);
        }
        let mut done_3 = block(async {
            let source = world
                .call(
                    &this,
                    "_source_for_platform_event_auth",
                    Args::new([update.clone()]),
                )
                .await?;
            world.call(&this, "_accept_update", Args::default()).await?;
            world
                .wait(
                    world
                        .call(
                            &handler,
                            "__call__",
                            Args::new([event.clone(), source.clone()]),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(&this, "_fail_update_preparation", Args::default())
                        .await?;
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] gateway_platform_event dispatch error"),
                                world.get(&this, "name").await?,
                            ])
                            .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._build_ptb_requests`
fn telegram_adapter_build_ptb_requests(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let disable_fallback = Val::Bool(
            contains(
                world,
                &set(
                    world,
                    vec![text("1"), text("true"), text("yes"), text("on")],
                )
                .await?,
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "os:getenv",
                                    Args::new([
                                        text("HERMES_TELEGRAM_DISABLE_FALLBACK_IPS"),
                                        text(""),
                                    ]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        );
        let mut fallback_ips = if world.is_true(&disable_fallback).await? {
            list(vec![])
        } else {
            world.call(&this, "_fallback_ips", Args::default()).await?
        };
        let default_verify = call(
            world,
            "plugins.platforms.telegram.adapter:platform_ssl_context",
            Args::default(),
        )
        .await?;
        let verify = call(
            world,
            "plugins.platforms.telegram.adapter:telegram_verify",
            Args::new([
                world.get(&this, "config.extra").await?,
                default_verify.clone(),
            ]),
        )
        .await?;
        if !world.is_true(&fallback_ips).await? && !world.is_true(&disable_fallback).await? {
            let discovery_timeout = world
                .call(
                    &this,
                    "_env_float_clamped",
                    Args::new([
                        text("HERMES_TELEGRAM_FALLBACK_DISCOVERY_TIMEOUT"),
                        Val::Float(5.0),
                    ])
                    .with("min_value", Val::Float(0.0)),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("[%s] Discovering Telegram API fallback IPs via DNS-over-HTTPS…"),
                        world.get(&this, "name").await?,
                    ]),
                )
                .await?;
            let discovery = if is_same(&verify, &default_verify) {
                call(
                    world,
                    "plugins.platforms.telegram.adapter:discover_fallback_ips",
                    Args::default(),
                )
                .await?
            } else {
                call(
                    world,
                    "plugins.platforms.telegram.adapter:discover_fallback_ips",
                    Args::new([verify.clone()]),
                )
                .await?
            };
            let mut done_1 = block(async {
                fallback_ips = world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:_await_with_thread_deadline",
                            Args::new([discovery.clone()])
                                .with("timeout", discovery_timeout.clone()),
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Telegram fallback-IP discovery failed after %.0fs; using seed IPv4 Telegram API IPs so a blackholed IPv6 hostname path cannot hang initialize() (#87015): %s"), world.get(&this, "name").await?, discovery_timeout.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([exc.clone(), call(world, "plugins.platforms.telegram.adapter:env_proxy_for_redaction", Args::default()).await?])).await?])).await?;
fallback_ips = call(world, "builtins:list", Args::new([world.look_up("plugins.platforms.telegram.adapter:SEED_FALLBACK_IPS").await?])).await?;
Ok(Flow::Next)
}).await;
                }
            } else if matches!(done_1, Ok(Flow::Next)) {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "info",
                            Args::new([
                                text("[%s] Auto-discovered Telegram fallback IPs: %s"),
                                world.get(&this, "name").await?,
                                world
                                    .call(&text(", "), "join", Args::new([fallback_ips.clone()]))
                                    .await?,
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let value_3 = call(
            world,
            "plugins.platforms.telegram.adapter:resolve_proxy_url",
            Args::new([text("TELEGRAM_PROXY")])
                .with(
                    "target_hosts",
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:proxy_target_hosts",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "config.extra").await?,
                                    "get",
                                    Args::new([text("base_url")]),
                                )
                                .await?,
                            fallback_ips.clone(),
                        ]),
                    )
                    .await?,
                )
                .with(
                    "configured",
                    world
                        .call(
                            &world.get(&this, "config.extra").await?,
                            "get",
                            Args::new([text("proxy_url")]),
                        )
                        .await?,
                ),
        )
        .await?;
        let proxy_url = value_3.clone();
        world.set(&this, "_ptb_proxy_url", value_3.clone()).await?;
        if world.is_true(&fallback_ips).await? && !world.is_true(&proxy_url).await? {
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[%s] Telegram fallback IPs active: %s"),
                        world.get(&this, "name").await?,
                        world
                            .call(&text(", "), "join", Args::new([fallback_ips.clone()]))
                            .await?,
                    ]),
                )
                .await?;
        } else if world.is_true(&proxy_url).await? {
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[%s] Proxy detected; passing explicitly to HTTPXRequest: %s"),
                        world.get(&this, "name").await?,
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:safe_proxy_url_for_log",
                            Args::new([proxy_url.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        } else if world.is_true(&disable_fallback).await? {
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[%s] Telegram fallback-IP transport disabled via env"),
                        world.get(&this, "name").await?,
                    ]),
                )
                .await?;
        }
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "plugins.platforms.telegram.adapter:build_ptb_requests",
                Args::new([world
                    .look_up("plugins.platforms.telegram.adapter:HTTPXRequest")
                    .await?])
                .with("fallback_ips", fallback_ips.clone())
                .with("proxy_url", proxy_url.clone())
                .with("verify", verify.clone()),
            )
            .await?,
        )
        .await?;
        let request = part_4;
        let get_updates_request = part_5;
        Ok(Val::tuple([
            request.clone(),
            world
                .call(
                    &this,
                    "_instrument_polling_request",
                    Args::new([get_updates_request.clone()]),
                )
                .await?,
        ]))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._initialize_app_with_retries`
fn telegram_adapter_initialize_app_with_retries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let builder = locals.take("builder");
        let max_connect = Val::Int(8);
        let init_timeout = call(
            world,
            "plugins.platforms.telegram.adapter:env_float",
            Args::new([text("HERMES_TELEGRAM_INIT_TIMEOUT"), Val::Float(30.0)]),
        )
        .await?;
        let total_deadline = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &world
                    .call(
                        &call(world, "asyncio:get_running_loop", Args::default()).await?,
                        "time",
                        Args::default(),
                    )
                    .await?,
                &op(world, Op::Mul, &init_timeout, &max_connect).await?,
            )
            .await?,
            &Val::Float(120.0),
        )
        .await?;
        let timed_out = {
            let mut shown_1 = String::new();
            shown_1.push_str("Telegram initialization timed out after ");
            shown_1 += &shown(world, &max_connect, ' ', "").await?;
            shown_1.push_str(" attempts (");
            shown_1 += &shown(world, &init_timeout, ' ', ".0f").await?;
            shown_1.push_str("s each)");
            Val::from(shown_1)
        };
        let mut wait = Val::None;
        let mut init_err = Val::None;
        let mut old_app = Val::None;
        let mut each_2 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([max_connect.clone()])).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let attempt = thing_3;
            let mut rebuild_app = Val::Bool(false);
            let mut done_4 = block(async {
if ordered(world, &world.call(&call(world, "asyncio:get_running_loop", Args::default()).await?, "time", Args::default()).await?, &total_deadline, std::cmp::Ordering::is_ge).await? {
return Err(raised(world, &call(world, "builtins:OSError", Args::new([{ let mut shown_5 = String::new();
shown_5 += &shown(world, &timed_out, ' ', "").await?;
shown_5.push_str(" — total connect watchdog deadline (");
shown_5 += &shown(world, &op(world, Op::Add, &op(world, Op::Mul, &init_timeout, &max_connect).await?, &Val::Float(120.0)).await?, ' ', ".0f").await?;
shown_5.push_str("s) exceeded. Check network connectivity to api.telegram.org or set HERMES_TELEGRAM_HTTP_CONNECT_TIMEOUT / HERMES_TELEGRAM_INIT_TIMEOUT to a lower value.");
Val::from(shown_5) }])).await?).await);
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Connecting to Telegram (attempt %d/%d)…"), world.get(&this, "name").await?, op(world, Op::Add, &attempt, &Val::Int(1)).await?, max_connect.clone()])).await?;
world.wait(call(world, "plugins.platforms.telegram.adapter:_await_with_thread_deadline", Args::new([world.call(&world.get(&this, "_app").await?, "initialize", Args::default()).await?]).with("timeout", init_timeout.clone()).with("on_abandon", world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._initialize_app_with_retries.<locals>.<lambda>", &[], telegram_adapter_initialize_app_with_retries_lambda, vec![Param { name: "app", kind: "", default: Some(world.get(&this, "_app").await?) }], &[])).with("label", text("telegram-init"))).await?).await?;
return Ok(Flow::Break);
}).await;
            if let Err(error_6) = &done_4 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:TimeoutError")?).await? {
                    done_4 = block(async {
rebuild_app = Val::Bool(true);
if ordered(world, &attempt, &op(world, Op::Sub, &max_connect, &Val::Int(1)).await?, std::cmp::Ordering::is_ge).await? {
return Err(raised(world, &call(world, "builtins:OSError", Args::new([{ let mut shown_7 = String::new();
shown_7 += &shown(world, &timed_out, ' ', "").await?;
shown_7.push_str(". Check network connectivity to api.telegram.org or set HERMES_TELEGRAM_HTTP_CONNECT_TIMEOUT to a lower value.");
Val::from(shown_7) }])).await?).await);
}
wait = call(world, "builtins:min", Args::new([op(world, Op::Pow, &Val::Int(2), &attempt).await?, Val::Int(15)])).await?;
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Connect attempt %d/%d timed out after %.0fs — retrying in %ds"), world.get(&this, "name").await?, op(world, Op::Add, &attempt, &Val::Int(1)).await?, max_connect.clone(), init_timeout.clone(), wait.clone()])).await?;
world.wait(call(world, "asyncio:sleep", Args::new([wait.clone()])).await?).await?;
Ok(Flow::Next)
}).await;
                } else if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    init_err = Val::from(error_6.clone());
                    done_4 = block(async {
                        rebuild_app = Val::Bool(true);
                        if (!(world
                            .is_instance(&init_err, &world.name("builtins:OSError")?)
                            .await?)
                            && !(world
                                .is_true(
                                    &world
                                        .call(
                                            &this,
                                            "_looks_like_network_error",
                                            Args::new([init_err.clone()]),
                                        )
                                        .await?,
                                )
                                .await?))
                            || (ordered(
                                world,
                                &attempt,
                                &op(world, Op::Sub, &max_connect, &Val::Int(1)).await?,
                                std::cmp::Ordering::is_ge,
                            )
                            .await?)
                        {
                            return Err(error_6.clone());
                        }
                        wait = call(
                            world,
                            "builtins:min",
                            Args::new([
                                op(world, Op::Pow, &Val::Int(2), &attempt).await?,
                                Val::Int(15),
                            ]),
                        )
                        .await?;
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.telegram.adapter:logger")
                                    .await?,
                                "warning",
                                Args::new([
                                    text("[%s] Connect attempt %d/%d failed: %s — retrying in %ds"),
                                    world.get(&this, "name").await?,
                                    op(world, Op::Add, &attempt, &Val::Int(1)).await?,
                                    max_connect.clone(),
                                    init_err.clone(),
                                    wait.clone(),
                                ]),
                            )
                            .await?;
                        world
                            .wait(call(world, "asyncio:sleep", Args::new([wait.clone()])).await?)
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                    done_4 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Connect attempt %d/%d interrupted by %s — propagating"), world.get(&this, "name").await?, op(world, Op::Add, &attempt, &Val::Int(1)).await?, max_connect.clone(), if world.is_instance(&item(world, &call(world, "sys:exc_info", Args::default()).await?, &Val::Int(1)).await?, &world.look_up("asyncio:CancelledError").await?).await? { text("CancelledError") } else { world.get(&call(world, "builtins:type", Args::new([item(world, &call(world, "sys:exc_info", Args::default()).await?, &Val::Int(1)).await?])).await?, "__name__").await? }])).await?;
return Err(error_6.clone());
}).await;
                }
            }
            let end_8 = block(async {
                if world.is_true(&rebuild_app).await?
                    && (ordered(
                        world,
                        &attempt,
                        &op(world, Op::Sub, &max_connect, &Val::Int(1)).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                {
                    old_app = world.get(&this, "_app").await?;
                    world
                        .set(
                            &this,
                            "_app",
                            world.call(&builder, "build", Args::default()).await?,
                        )
                        .await?;
                    world
                        .set(&this, "_bot", world.get(&this, "_app.bot").await?)
                        .await?;
                    world
                        .call(
                            &this,
                            "_wire_plugin_handlers",
                            Args::new([world.get(&this, "_app").await?]),
                        )
                        .await?;
                    world
                        .call(
                            &this,
                            "_register_handlers",
                            Args::new([world.get(&this, "_app").await?]),
                        )
                        .await?;
                    let scope_9 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_9).await?;
                    let done_10 = block(async {
                        world
                            .wait(
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:_shutdown_abandoned_app",
                                    Args::new([old_app.clone()]),
                                )
                                .await?,
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_9, done_10).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Next)
            })
            .await?;
            match end_8 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._initialize_app_with_retries.<locals>.<lambda>`
fn telegram_adapter_initialize_app_with_retries_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let app = locals.take("app");
        Ok(call(
            world,
            "plugins.platforms.telegram.adapter:_shutdown_abandoned_app",
            Args::new([app.clone()]),
        )
        .await?)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._cold_boot_drop_pending`
fn telegram_adapter_cold_boot_drop_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let is_reconnect = locals.take("is_reconnect");
        let drop_pending = if !world.is_true(&is_reconnect).await? {
            world.get(&this, "_drop_pending_on_cold_boot").await?
        } else {
            Val::Bool(false)
        };
        if !world.is_true(&is_reconnect).await? {
            world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[%s] Cold boot: %s Telegram updates queued while offline (platforms.telegram.extra.drop_pending_on_cold_boot: %s)"), world.get(&this, "name").await?, if world.is_true(&drop_pending).await? { text("dropping") } else { text("preserving") }, if world.is_true(&world.get(&this, "_drop_pending_on_cold_boot").await?).await? { text("true") } else { text("false") }])).await?;
        }
        Ok(drop_pending.clone())
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_mode`
fn telegram_adapter_start_polling_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let is_reconnect = locals.take("is_reconnect");
        world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_delete_webhook_best_effort",
                        Args::default().with(
                            "require_success",
                            Val::Bool(!world.is_true(&is_reconnect).await?),
                        ),
                    )
                    .await?,
            )
            .await?;
        let loop_ = Shared::of(call(world, "asyncio:get_running_loop", Args::default()).await?);
        let polling_error_callback = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_mode.<locals>._polling_error_callback", &[], telegram_adapter_start_polling_mode_polling_error_callback, vec![Param { name: "error", kind: "", default: None }], &[("loop", &loop_), ("self", &this)]);
        let new_1 = polling_error_callback.clone();
        world
            .set(&this.get(), "_polling_error_callback_ref", new_1)
            .await?;
        let drop_pending = world
            .call(
                &this.get(),
                "_cold_boot_drop_pending",
                Args::default().with("is_reconnect", is_reconnect.clone()),
            )
            .await?;
        let polling_started = world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_start_polling_resilient",
                        Args::default()
                            .with("drop_pending_updates", drop_pending.clone())
                            .with("error_callback", polling_error_callback.clone())
                            .with(
                                "require_progress",
                                Val::Bool(!world.is_true(&is_reconnect).await?),
                            ),
                    )
                    .await?,
            )
            .await?;
        if !world.is_true(&polling_started).await? {
            world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Connected in degraded Telegram mode: gateway is alive, polling will be retried in the background"), world.get(&this.get(), "name").await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_mode.<locals>._polling_error_callback`
fn telegram_adapter_start_polling_mode_polling_error_callback(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let loop_ = locals.shared("loop");
        let this = locals.shared("self");
        if world
            .is_true(&world.get(&this.get(), "_teardown_started").await?)
            .await?
            || world
                .is_true(
                    &world
                        .call(&this.get(), "_recovery_in_flight", Args::default())
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &world
                    .call(
                        &this.get(),
                        "_looks_like_polling_conflict",
                        Args::new([error.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(&this.get(), "_disarm_ptb_retry_loop", Args::default())
                .await?;
            world
                .call(
                    &this.get(),
                    "_spawn_polling_recovery",
                    Args::new([
                        loop_.get(),
                        world
                            .call(
                                &this.get(),
                                "_handle_polling_conflict",
                                Args::new([error.clone()]),
                            )
                            .await?,
                    ]),
                )
                .await?;
        } else if world
            .is_true(
                &world
                    .call(
                        &this.get(),
                        "_looks_like_network_error",
                        Args::new([error.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("[%s] Telegram network error, scheduling reconnect: %s"),
                        world.get(&this.get(), "name").await?,
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:_redact_telegram_error_text",
                            Args::new([
                                error.clone(),
                                world.get(&this.get(), "_ptb_proxy_url").await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &this.get(),
                    "_spawn_polling_recovery",
                    Args::new([
                        loop_.get(),
                        world
                            .call(
                                &this.get(),
                                "_handle_polling_network_error",
                                Args::new([error.clone()]),
                            )
                            .await?,
                    ]),
                )
                .await?;
        } else {
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "error",
                    Args::new([
                        text("[%s] Telegram polling error: %s"),
                        world.get(&this.get(), "name").await?,
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:_redact_telegram_error_text",
                            Args::new([
                                error.clone(),
                                world.get(&this.get(), "_ptb_proxy_url").await?,
                            ]),
                        )
                        .await?,
                    ])
                    .with(
                        "exc_info",
                        Val::Bool(
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:describe_proxy_error",
                                Args::new([
                                    error.clone(),
                                    world.get(&this.get(), "_ptb_proxy_url").await?,
                                ]),
                            )
                            .await?
                            .is_none(),
                        ),
                    ),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._set_status_indicator`
fn telegram_adapter_set_status_indicator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let online = locals.take("online");
        let set_status_indicator = world
            .look_up("plugins.platforms.telegram.telegram_status_indicator:set_status_indicator")
            .await?;
        world
            .wait(
                world
                    .call(
                        &set_status_indicator,
                        "__call__",
                        Args::new([this.clone(), online.clone()]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._cancel_pending_delivery_tasks`
fn telegram_adapter_cancel_pending_delivery_tasks(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let current_task = call(world, "asyncio:current_task", Args::default()).await?;
        let pending_tasks = world
            .call(
                &this,
                "_collect_live_tasks",
                Args::new([
                    list({
                        let mut all_1 = Vec::new();
                        all_1.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &world.get(&this, "_media_group_tasks").await?,
                                            "values",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_1.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &world.get(&this, "_pending_photo_batch_tasks").await?,
                                            "values",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_1.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &world.get(&this, "_pending_text_batch_tasks").await?,
                                            "values",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_1.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &call(
                                                world,
                                                "builtins:getattr",
                                                Args::new([
                                                    this.clone(),
                                                    text("_committed_flush_tasks"),
                                                    NewDict::default().done(),
                                                ]),
                                            )
                                            .await?,
                                            "values",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_1.push(
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([this.clone(), text("_polling_error_task"), Val::None]),
                            )
                            .await?,
                        );
                        all_1.push(
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    this.clone(),
                                    text("_polling_progress_verifier_task"),
                                    Val::None,
                                ]),
                            )
                            .await?,
                        );
                        all_1.push(
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    this.clone(),
                                    text("_held_inbound_redispatch_task"),
                                    Val::None,
                                ]),
                            )
                            .await?,
                        );
                        all_1
                    }),
                    current_task.clone(),
                ]),
            )
            .await?;
        let awaitable_tasks = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &pending_tasks).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let t = thing_4;
                if !(world
                    .is_true(&call(world, "asyncio:isfuture", Args::new([t.clone()])).await?)
                    .await?
                    || world
                        .is_true(&call(world, "asyncio:iscoroutine", Args::new([t.clone()])).await?)
                        .await?)
                {
                    continue;
                }
                all_2.push(t.clone());
            }
            all_2
        });
        let mut each_5 = Each::of(world, &pending_tasks).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let task = thing_6;
            world.call(&task, "cancel", Args::default()).await?;
        }
        if world.is_true(&awaitable_tasks).await? {
            world
                .wait(
                    call(
                        world,
                        "asyncio:gather",
                        Args::default()
                            .all(&awaitable_tasks, world)
                            .await?
                            .with("return_exceptions", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?;
        }
        if world
            .is_true(
                &world
                    .call(&this, "_is_permanent_fatal", Args::default())
                    .await?,
            )
            .await?
        {
            let n_pending = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "_pending_text_batches").await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "_pending_photo_batches").await?]),
                    )
                    .await?,
                )
                .await?,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_media_group_events").await?]),
                )
                .await?,
            )
            .await?;
            if world.is_true(&n_pending).await? {
                world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[Telegram] Non-retryable fatal teardown; discarding %d pending inbound batch(es)"), n_pending.clone()])).await?;
            }
        } else {
            world
                .call(&this, "_salvage_buffered_inbound", Args::default())
                .await?;
        }
        let mut each_7 = Each::of(
            world,
            &Val::tuple([
                world.get(&this, "_media_group_tasks").await?,
                world.get(&this, "_media_group_events").await?,
                world.get(&this, "_pending_photo_batch_tasks").await?,
                world.get(&this, "_pending_photo_batches").await?,
                world.get(&this, "_pending_text_batch_tasks").await?,
                world.get(&this, "_pending_text_batches").await?,
            ]),
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let d = thing_8;
            world.call(&d, "clear", Args::default()).await?;
        }
        world
            .call(
                &this,
                "_clear_task_attrs_except",
                Args::new([
                    current_task.clone(),
                    text("_polling_error_task"),
                    text("_polling_progress_verifier_task"),
                    text("_held_inbound_redispatch_task"),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._await_disconnect_step`
fn telegram_adapter_await_disconnect_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let awaitable = locals.take("awaitable");
        let timeout = locals.take("timeout");
        let step = locals.take("step");
        let task = call(
            world,
            "asyncio:ensure_future",
            Args::new([awaitable.clone()]),
        )
        .await?;
        let mut done = Val::None;
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &world
                    .wait(
                        call(
                            world,
                            "asyncio:wait",
                            Args::new([set(world, vec![task.clone()]).await?]).with(
                                "timeout",
                                if ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_gt)
                                    .await?
                                {
                                    timeout.clone()
                                } else {
                                    Val::None
                                },
                            ),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?;
            done = part_2;
            let _pending = part_3;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &world.look_up("asyncio:CancelledError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    world.call(&task, "cancel", Args::default()).await?;
                    world
                        .call(
                            &task,
                            "add_done_callback",
                            Args::new([world
                                .look_up(
                                    "plugins.platforms.telegram.adapter:_consume_abandoned_task",
                                )
                                .await?]),
                        )
                        .await?;
                    return Err(error_4.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if contains(world, &done, &task).await? {
            let scope_5 = call(
                world,
                "contextlib:suppress",
                Args::new([world.look_up("asyncio:CancelledError").await?]),
            )
            .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                world.wait(task.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(Val::Bool(true));
        }
        world.call(&task, "cancel", Args::default()).await?;
        world
            .call(
                &task,
                "add_done_callback",
                Args::new([world
                    .look_up("plugins.platforms.telegram.adapter:_consume_abandoned_task")
                    .await?]),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("plugins.platforms.telegram.adapter:logger")
                    .await?,
                "warning",
                Args::new([
                    text("[%s] %s timed out after %.1fs during disconnect; continuing teardown"),
                    world.get(&this, "name").await?,
                    step.clone(),
                    timeout.clone(),
                ]),
            )
            .await?;
        Ok(Val::Bool(false))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._retrigger_typing`
fn telegram_adapter_retrigger_typing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.shared("chat_id");
        let metadata = locals.shared("metadata");
        let final_ = Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &Val::tuple([text("notify"), text("job_id")])).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let k = thing_4;
                if (world
                    .is_true(
                        &world
                            .call(
                                &{
                                    let first_5 = metadata.get();
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([k.clone()]),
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
        });
        if world.is_true(&final_).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([this.get(), text("config"), Val::None]),
                            )
                            .await?,
                            text("typing_indicator"),
                            Val::Bool(true),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let tasks = Shared::of(
            world
                .call(
                    &world.get(&this.get(), "__dict__").await?,
                    "setdefault",
                    Args::new([
                        text("_telegram_typing_retrigger_tasks"),
                        NewDict::default().done(),
                    ]),
                )
                .await?,
        );
        let sent_at = world
            .call(
                &world.get(&this.get(), "__dict__").await?,
                "setdefault",
                Args::new([
                    text("_telegram_typing_retrigger_at"),
                    NewDict::default().done(),
                ]),
            )
            .await?;
        let key = Shared::of(call(world, "builtins:str", Args::new([chat_id.get()])).await?);
        let in_flight = world
            .call(&tasks.get(), "get", Args::new([key.get()]))
            .await?;
        if !in_flight.is_none()
            && !(world
                .is_true(&world.call(&in_flight, "done", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let loop_ = call(world, "asyncio:get_running_loop", Args::default()).await?;
        let now = world.call(&loop_, "time", Args::default()).await?;
        if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &now,
                &world
                    .call(
                        &sent_at,
                        "get",
                        Args::new([
                            key.get(),
                            call(world, "builtins:float", Args::new([text("-inf")])).await?,
                        ]),
                    )
                    .await?,
            )
            .await?,
            &call(
                world,
                "builtins:getattr",
                Args::new([
                    this.get(),
                    text("_telegram_typing_retrigger_interval"),
                    Val::Float(2.0),
                ]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let new_6 = now.clone();
        put_item(world, &sent_at, &key.get(), new_6).await?;
        let quiet = world.closure(
            "plugins.platforms.telegram.adapter:TelegramAdapter._retrigger_typing.<locals>._quiet",
            &["async"],
            telegram_adapter_retrigger_typing_quiet,
            vec![],
            &[
                ("chat_id", &chat_id),
                ("metadata", &metadata),
                ("self", &this),
            ],
        );
        let task = world
            .call(
                &loop_,
                "create_task",
                Args::new([world.call(&quiet, "__call__", Args::default()).await?]),
            )
            .await?;
        let new_7 = task.clone();
        put_item(world, &tasks.get(), &key.get(), new_7).await?;
        world.call(&task, "add_done_callback", Args::new([world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._retrigger_typing.<locals>.<lambda>", &[], telegram_adapter_retrigger_typing_lambda, vec![Param { name: "done", kind: "", default: None }], &[("key", &key), ("tasks", &tasks)])])).await?;
        let tracked = call(
            world,
            "builtins:getattr",
            Args::new([this.get(), text("_background_tasks"), Val::None]),
        )
        .await?;
        if world
            .is_instance(&tracked, &world.name("builtins:set")?)
            .await?
        {
            world
                .call(&tracked, "add", Args::new([task.clone()]))
                .await?;
            world
                .call(
                    &task,
                    "add_done_callback",
                    Args::new([world.get(&tracked, "discard").await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._retrigger_typing.<locals>._quiet`
fn telegram_adapter_retrigger_typing_quiet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat_id = locals.shared("chat_id");
        let metadata = locals.shared("metadata");
        let this = locals.shared("self");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .wait(
                    world
                        .call(
                            &this.get(),
                            "send_typing",
                            Args::new([chat_id.get()]).with("metadata", metadata.get()),
                        )
                        .await?,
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
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._retrigger_typing.<locals>.<lambda>`
fn telegram_adapter_retrigger_typing_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let done = locals.take("done");
        let key = locals.shared("key");
        let tasks = locals.shared("tasks");
        Ok({
            let first_1 = Val::Bool(is_same(
                &world
                    .call(&tasks.get(), "get", Args::new([key.get()]))
                    .await?,
                &done,
            ));
            if world.is_true(&first_1).await? {
                world
                    .call(&tasks.get(), "pop", Args::new([key.get(), Val::None]))
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send`
fn telegram_adapter_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let content = locals.take("content");
        let reply_to = locals.take("reply_to");
        let metadata = locals.take("metadata");
        if !(world.is_true(&world.get(&this, "_bot").await?).await?) {
            let mut live = world
                .call(&this, "_replacement_telegram_adapter", Args::default())
                .await?;
            if !live.is_none() {
                return world
                    .wait(
                        world
                            .call(
                                &live,
                                "send",
                                Args::new([
                                    chat_id.clone(),
                                    content.clone(),
                                    reply_to.clone(),
                                    metadata.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await;
            }
            if world
                .is_true(
                    &world
                        .call(&this, "_is_permanent_fatal", Args::default())
                        .await?,
                )
                .await?
                || !(world
                    .is_true(
                        &world
                            .wait(
                                world
                                    .call(&this, "_wait_for_reconnection", Args::default())
                                    .await?,
                            )
                            .await?,
                    )
                    .await?)
            {
                return call(
                    world,
                    "plugins.platforms.telegram.adapter:SendResult",
                    Args::default()
                        .with("success", Val::Bool(false))
                        .with("error", text("Not connected"))
                        .with(
                            "retryable",
                            Val::Bool(
                                !(world
                                    .is_true(
                                        &world
                                            .call(&this, "_is_permanent_fatal", Args::default())
                                            .await?,
                                    )
                                    .await?),
                            ),
                        ),
                )
                .await;
            }
            live = world
                .call(&this, "_replacement_telegram_adapter", Args::default())
                .await?;
            if !(world.is_true(&world.get(&this, "_bot").await?).await?) && !live.is_none() {
                return world
                    .wait(
                        world
                            .call(
                                &live,
                                "send",
                                Args::new([
                                    chat_id.clone(),
                                    content.clone(),
                                    reply_to.clone(),
                                    metadata.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await;
            }
            if !(world.is_true(&world.get(&this, "_bot").await?).await?) {
                return call(
                    world,
                    "plugins.platforms.telegram.adapter:SendResult",
                    Args::default()
                        .with("success", Val::Bool(false))
                        .with("error", text("Not connected"))
                        .with("retryable", Val::Bool(true)),
                )
                .await;
            }
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), text("_send_path_degraded"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "plugins.platforms.telegram.adapter:SendResult",
                Args::default()
                    .with("success", Val::Bool(false))
                    .with("error", text("send_path_degraded"))
                    .with("retryable", Val::Bool(true)),
            )
            .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.telegram.adapter:is_visually_empty",
                    Args::new([content.clone()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "plugins.platforms.telegram.adapter:SendResult",
                Args::default()
                    .with("success", Val::Bool(true))
                    .with("message_id", Val::None),
            )
            .await;
        }
        let mut result = Val::None;
        let scope_1 = world
            .call(&this, "_chat_send_lock", Args::new([chat_id.clone()]))
            .await?;
        enter_async(world, &scope_1).await?;
        let done_2 = block(async {
            result = world
                .wait(
                    world
                        .call(
                            &this,
                            "_send_text_locked",
                            Args::new([
                                chat_id.clone(),
                                content.clone(),
                                reply_to.clone(),
                                metadata.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "plugins.platforms.telegram.adapter:explain_username_chat_not_found",
            Args::new([result.clone(), chat_id.clone()]),
        )
        .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_or_update_status`
fn telegram_adapter_send_or_update_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let status_key = locals.take("status_key");
        let content = locals.take("content");
        let metadata = locals.take("metadata");
        let send_or_update_status = world
            .look_up("plugins.platforms.telegram.telegram_status:send_or_update_status")
            .await?;
        world
            .wait(
                world
                    .call(
                        &send_or_update_status,
                        "__call__",
                        Args::new([
                            this.clone(),
                            chat_id.clone(),
                            status_key.clone(),
                            content.clone(),
                        ])
                        .with("metadata", metadata.clone()),
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._send_overflow_continuation`
fn telegram_adapter_send_overflow_continuation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let chunk = locals.take("chunk");
        let reply_to_id = locals.take("reply_to_id");
        let thread_kwargs = locals.take("thread_kwargs");
        let thread_id = locals.take("thread_id");
        let mut metadata = locals.take("metadata");
        let finalize = locals.take("finalize");
        let base = {
            let new_1 = NewDict::default();
            new_1
                .all(
                    &world
                        .call(&this, "_link_preview_kwargs", Args::default())
                        .await?,
                    world,
                )
                .await?;
            new_1
                .all(
                    &world
                        .call(&this, "_notification_kwargs", Args::new([metadata.clone()]))
                        .await?,
                    world,
                )
                .await?;
            new_1.done()
        };
        let mut text_ = Val::None;
        let mut send_err = Val::None;
        let mut gone = Val::None;
        let mut retry_thread_kwargs = Val::None;
        let mut retry_err = Val::None;
        let mut each_2 = Each::of(
            world,
            &if world.is_true(&finalize).await? {
                Val::tuple([Val::Bool(true), Val::Bool(false)])
            } else {
                Val::tuple([Val::Bool(false)])
            },
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let use_markdown = thing_3;
            let mut done_4 = block(async {
text_ = if world.is_true(&use_markdown).await? { call(world, "plugins.platforms.telegram.adapter:_separate_chunk_indicator_from_fence", Args::new([world.call(&this, "format_message", Args::new([chunk.clone()])).await?])).await? } else { if world.is_true(&finalize).await? { call(world, "plugins.platforms.telegram.adapter:_strip_mdv2", Args::new([chunk.clone()])).await? } else { chunk.clone() } };
return Ok(Flow::Return(world.wait(call(world, "plugins.platforms.telegram.adapter:_await_with_thread_deadline", Args::new([world.call(&world.get(&this, "_bot").await?, "send_message", Args::default().with("chat_id", call(world, "plugins.platforms.telegram.adapter:normalize_telegram_chat_id", Args::new([chat_id.clone()])).await?).with("text", text_.clone()).with("parse_mode", if world.is_true(&use_markdown).await? { world.get(&world.look_up("plugins.platforms.telegram.adapter:ParseMode").await?, "MARKDOWN_V2").await? } else { Val::None }).with("reply_to_message_id", reply_to_id.clone()).all_named(&thread_kwargs, world).await?.all_named(&base, world).await?).await?]).with("timeout", world.look_up("plugins.platforms.telegram.adapter:_TEXT_SEND_DEADLINE").await?).with("label", text("telegram-send")).with("dump_on_blocked_loop", Val::Bool(false))).await?).await?));
}).await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    send_err = Val::from(error_5.clone());
                    done_4 = block(async {
gone = { let first_7 = thread_id.clone();
if world.is_true(&first_7).await? { { let first_6 = call(world, "plugins.platforms.telegram.adapter:dead_topic_may_reroute", Args::new([chat_id.clone(), metadata.clone()])).await?;
if world.is_true(&first_6).await? { call(world, "plugins.platforms.telegram.adapter:topic_gone", Args::new([chat_id.clone(), send_err.clone()])).await? } else { first_6 } } } else { first_7 } };
if world.is_true(&gone).await? || world.is_true(&world.call(&this, "_is_reply_anchor_missing_error", Args::new([send_err.clone()])).await?).await? {
if world.is_true(&gone).await? {
retry_thread_kwargs = { let new_8 = NewDict::default();
new_8.all(&thread_kwargs, world).await?;
new_8.put(text("reply_to_message_id"), reply_to_id.clone());
new_8.done() };
metadata = { let new_9 = NewDict::default();
new_9.all(&{ let first_10 = metadata.clone();
if world.is_true(&first_10).await? { first_10 } else { NewDict::default().done() } }, world).await?;
new_9.put(text("telegram_dm_topic_reply_fallback"), Val::Bool(true));
new_9.done() };
}
else {
retry_thread_kwargs = world.call(&this, "_thread_kwargs_for_send", Args::new([chat_id.clone(), thread_id.clone(), metadata.clone()]).with("reply_to_message_id", Val::None)).await?;
}
let mut done_11 = block(async {
return Ok(Flow::Return(world.wait(world.call(&this, "_send_with_dm_topic_reply_anchor_retry", Args::new([world.get(&this, "_bot.send_message").await?, { let new_12 = NewDict::default();
new_12.put(text("chat_id"), call(world, "plugins.platforms.telegram.adapter:normalize_telegram_chat_id", Args::new([chat_id.clone()])).await?);
new_12.put(text("text"), if world.is_true(&finalize).await? { call(world, "plugins.platforms.telegram.adapter:_strip_mdv2", Args::new([chunk.clone()])).await? } else { chunk.clone() });
new_12.all(&retry_thread_kwargs, world).await?;
new_12.all(&base, world).await?;
new_12.done() }, metadata.clone(), text("overflow")]).with("deadline", world.look_up("plugins.platforms.telegram.adapter:_TEXT_SEND_DEADLINE").await?).with("same_thread_retried", call(world, "builtins:bool", Args::new([gone.clone()])).await?)).await?).await?));
}).await;
if let Err(error_13) = &done_11 {
let error_13 = error_13.clone();
if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
retry_err = Val::from(error_13.clone());
done_11 = block(async {
if (!call(world, "builtins:getattr", Args::new([retry_err.clone(), text("retry_after"), Val::None])).await?.is_none()) || (contains(world, &world.call(&call(world, "builtins:str", Args::new([retry_err.clone()])).await?, "lower", Args::default()).await?, &text("retry after")).await?) {
return Ok(Flow::Return(call(world, "plugins.platforms.telegram.adapter:_flood_cap_result", Args::new([{ let first_14 = call(world, "plugins.platforms.telegram.adapter:flood_wait_seconds", Args::new([retry_err.clone()])).await?;
if world.is_true(&first_14).await? { first_14 } else { Val::Float(30.0) } }])).await?));
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Overflow continuation retry failed: %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([retry_err.clone()])).await?])).await?;
return Ok(Flow::Return(Val::None));
}).await;
}
}
match done_11? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
if (!call(world, "builtins:getattr", Args::new([send_err.clone(), text("retry_after"), Val::None])).await?.is_none()) || (contains(world, &world.call(&call(world, "builtins:str", Args::new([send_err.clone()])).await?, "lower", Args::default()).await?, &text("retry after")).await?) {
return Ok(Flow::Return(call(world, "plugins.platforms.telegram.adapter:_flood_cap_result", Args::new([{ let first_15 = call(world, "plugins.platforms.telegram.adapter:flood_wait_seconds", Args::new([send_err.clone()])).await?;
if world.is_true(&first_15).await? { first_15 } else { Val::Float(30.0) } }])).await?));
}
if world.is_true(&use_markdown).await? {
return Ok(Flow::Continue);
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Overflow continuation send failed: %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([send_err.clone()])).await?])).await?;
return Ok(Flow::Return(Val::None));
}).await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_draft`
fn telegram_adapter_send_draft(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let draft_id = locals.take("draft_id");
        let content = locals.take("content");
        let metadata = locals.take("metadata");
        world
            .wait(
                world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.adapter:_flood_window")
                            .await?,
                        "send_draft",
                        Args::new([
                            this.clone(),
                            chat_id.clone(),
                            draft_id.clone(),
                            content.clone(),
                            metadata.clone(),
                        ]),
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._send_message_with_thread_fallback`
fn telegram_adapter_send_message_with_thread_fallback(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kwargs = locals.take("kwargs");
        if !(world.is_true(&world.get(&this, "_bot").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Not connected")]),
                )
                .await?,
            )
            .await);
        }
        let message_thread_id = world
            .call(&kwargs, "get", Args::new([text("message_thread_id")]))
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:_await_with_thread_deadline",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_bot").await?,
                                    "send_message",
                                    Args::default().all_named(&kwargs, world).await?,
                                )
                                .await?])
                            .with(
                                "timeout",
                                world
                                    .look_up(
                                        "plugins.platforms.telegram.adapter:_TEXT_SEND_DEADLINE",
                                    )
                                    .await?,
                            )
                            .with("label", text("telegram-send"))
                            .with("dump_on_blocked_loop", Val::Bool(false)),
                        )
                        .await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let send_err = Val::from(error_2.clone());
                done_1 = block(async {
if !message_thread_id.is_none() && world.is_true(&world.call(&this, "_is_bad_request_error", Args::new([send_err.clone()])).await?).await? && world.is_true(&world.call(&this, "_is_thread_not_found_error", Args::new([send_err.clone()])).await?).await? {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Thread %s not found for control message, retrying without message_thread_id"), world.get(&this, "name").await?, message_thread_id.clone()])).await?;
world.call(&this, "_prune_stale_dm_topic_binding", Args::new([world.call(&kwargs, "get", Args::new([text("chat_id")])).await?, message_thread_id.clone()])).await?;
return Ok(Flow::Return(world.wait(call(world, "plugins.platforms.telegram.adapter:_await_with_thread_deadline", Args::new([world.call(&world.get(&this, "_bot").await?, "send_message", Args::default().all_named(&call(world, "plugins.platforms.telegram.adapter:dead_topic_retry_kwargs", Args::new([kwargs.clone()])).await?, world).await?).await?]).with("timeout", world.look_up("plugins.platforms.telegram.adapter:_TEXT_SEND_DEADLINE").await?).with("label", text("telegram-send")).with("dump_on_blocked_loop", Val::Bool(false))).await?).await?));
}
return Err(error_2.clone());
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._send_control_message`
fn telegram_adapter_send_control_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let text_ = locals.take("text");
        let parse_mode = locals.take("parse_mode");
        let thread_id = locals.take("thread_id");
        let metadata = locals.take("metadata");
        let reply_markup = locals.take("reply_markup");
        let reply_to_mode = locals.take("reply_to_mode");
        let reply_to_id = world
            .call(
                &this,
                "_reply_to_message_id_for_send",
                Args::new([Val::None, metadata.clone()])
                    .with("reply_to_mode", reply_to_mode.clone()),
            )
            .await?;
        let kwargs = {
            let new_1 = NewDict::default();
            new_1.put(
                text("chat_id"),
                call(
                    world,
                    "plugins.platforms.telegram.adapter:normalize_telegram_chat_id",
                    Args::new([chat_id.clone()]),
                )
                .await?,
            );
            new_1.put(text("text"), text_.clone());
            new_1.put(text("parse_mode"), parse_mode.clone());
            new_1
                .all(
                    &world
                        .call(&this, "_link_preview_kwargs", Args::default())
                        .await?,
                    world,
                )
                .await?;
            new_1.done()
        };
        if !reply_markup.is_none() {
            put_item(world, &kwargs, &text("reply_markup"), reply_markup.clone()).await?;
        }
        put_item(
            world,
            &kwargs,
            &text("reply_to_message_id"),
            reply_to_id.clone(),
        )
        .await?;
        world
            .call(
                &kwargs,
                "update",
                Args::new([world
                    .call(
                        &this,
                        "_thread_kwargs_for_send",
                        Args::new([chat_id.clone(), thread_id.clone(), metadata.clone()])
                            .with("reply_to_message_id", reply_to_id.clone())
                            .with("reply_to_mode", reply_to_mode.clone()),
                    )
                    .await?]),
            )
            .await?;
        world
            .wait(
                world
                    .call(
                        &this,
                        "_send_message_with_thread_fallback",
                        Args::default().all_named(&kwargs, world).await?,
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_update_prompt`
fn telegram_adapter_send_update_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.take("chat_id");
        let prompt = locals.shared("prompt");
        let default = locals.shared("default");
        let metadata = locals.take("metadata");
        let build = world.closure(
            "plugins.platforms.telegram.adapter:TelegramAdapter.send_update_prompt.<locals>.build",
            &[],
            telegram_adapter_send_update_prompt_build,
            vec![],
            &[("default", &default), ("prompt", &prompt), ("self", &this)],
        );
        world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_send_prompt",
                        Args::new([
                            text("send_update_prompt"),
                            chat_id.clone(),
                            metadata.clone(),
                            build.clone(),
                        ])
                        .with(
                            "thread_id",
                            world
                                .call(
                                    &this.get(),
                                    "_metadata_thread_id",
                                    Args::new([metadata.clone()]),
                                )
                                .await?,
                        )
                        .with(
                            "reply_to_mode",
                            world.get(&this.get(), "_reply_to_mode").await?,
                        ),
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_update_prompt.<locals>.build`
fn telegram_adapter_send_update_prompt_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default = locals.shared("default");
        let prompt = locals.shared("prompt");
        let this = locals.shared("self");
        let default_hint = if world.is_true(&default.get()).await? {
            call(
                world,
                "plugins.platforms.telegram.adapter:t",
                Args::new([text("platform.telegram.prompt.default_hint")])
                    .with("default", default.get()),
            )
            .await?
        } else {
            text("")
        };
        let text_ = world
            .call(
                &this.get(),
                "format_message",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("☤ *");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "plugins.platforms.telegram.adapter:t",
                            Args::new([text("platform.telegram.prompt.update_header")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("*\n\n");
                    shown_1 += &shown(world, &prompt.get(), ' ', "").await?;
                    shown_1 += &shown(world, &default_hint, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        let mut counter = call(
            world,
            "builtins:getattr",
            Args::new([this.get(), text("_update_prompt_counter"), Val::None]),
        )
        .await?;
        if counter.is_none() {
            counter = call(
                world,
                "plugins.platforms.telegram.adapter:prompt_id_counter",
                Args::default(),
            )
            .await?;
            let new_2 = counter.clone();
            put_item(
                world,
                &world.get(&this.get(), "__dict__").await?,
                &text("_update_prompt_counter"),
                new_2,
            )
            .await?;
        }
        let prompt_id = call(world, "builtins:next", Args::new([counter.clone()])).await?;
        let keyboard = call(
            world,
            "plugins.platforms.telegram.adapter:InlineKeyboardMarkup",
            Args::new([list(vec![list(vec![
                call(
                    world,
                    "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                    Args::new([call(
                        world,
                        "plugins.platforms.telegram.adapter:t",
                        Args::new([text("platform.telegram.prompt.affirm")]),
                    )
                    .await?])
                    .with("callback_data", {
                        let mut shown_3 = String::new();
                        shown_3.push_str("update_prompt:y:");
                        shown_3 += &shown(world, &prompt_id, ' ', "").await?;
                        Val::from(shown_3)
                    }),
                )
                .await?,
                call(
                    world,
                    "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                    Args::new([call(
                        world,
                        "plugins.platforms.telegram.adapter:t",
                        Args::new([text("platform.telegram.prompt.negate")]),
                    )
                    .await?])
                    .with("callback_data", {
                        let mut shown_4 = String::new();
                        shown_4.push_str("update_prompt:n:");
                        shown_4 += &shown(world, &prompt_id, ' ', "").await?;
                        Val::from(shown_4)
                    }),
                )
                .await?,
            ])])]),
        )
        .await?;
        let new_5 = call(world, "builtins:str", Args::new([prompt_id.clone()])).await?;
        world.set(&this.get(), "_update_prompt_id", new_5).await?;
        Ok(Val::tuple([text_.clone(), keyboard.clone(), Val::None]))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._send_exec_approval_prompt`
fn telegram_adapter_send_exec_approval_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let prompt = locals.shared("prompt");
        let build = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._send_exec_approval_prompt.<locals>.build", &[], telegram_adapter_send_exec_approval_prompt_build, vec![], &[("prompt", &prompt), ("self", &this)]);
        world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_send_prompt",
                        Args::new([
                            text("send_exec_approval"),
                            world.get(&prompt.get(), "chat_id").await?,
                            world.get(&prompt.get(), "metadata").await?,
                            build.clone(),
                        ])
                        .with(
                            "parse_mode",
                            world
                                .get(
                                    &world
                                        .look_up("plugins.platforms.telegram.adapter:ParseMode")
                                        .await?,
                                    "HTML",
                                )
                                .await?,
                        )
                        .with(
                            "thread_id",
                            world
                                .call(
                                    &this.get(),
                                    "_metadata_thread_id",
                                    Args::new([world.get(&prompt.get(), "metadata").await?]),
                                )
                                .await?,
                        )
                        .with(
                            "reply_to_mode",
                            world.get(&this.get(), "_reply_to_mode").await?,
                        ),
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._send_exec_approval_prompt.<locals>.build`
fn telegram_adapter_send_exec_approval_prompt_build(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prompt = locals.shared("prompt");
        let this = locals.shared("self");
        let mut counter = call(
            world,
            "builtins:getattr",
            Args::new([this.get(), text("_approval_counter"), Val::None]),
        )
        .await?;
        if counter.is_none() {
            counter = call(
                world,
                "plugins.platforms.telegram.adapter:prompt_id_counter",
                Args::default(),
            )
            .await?;
            let new_1 = counter.clone();
            put_item(
                world,
                &world.get(&this.get(), "__dict__").await?,
                &text("_approval_counter"),
                new_1,
            )
            .await?;
        }
        let approval_id =
            Shared::of(call(world, "builtins:next", Args::new([counter.clone()])).await?);
        let buttons = list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &world.get(&prompt.get(), "actions").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
                let label = part_5;
                let choice = part_6;
                let _unused = part_7;
                all_2.push(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                        Args::new([label.clone()]).with("callback_data", {
                            let mut shown_8 = String::new();
                            shown_8.push_str("ea:");
                            shown_8 += &shown(world, &choice, ' ', "").await?;
                            shown_8.push_str(":");
                            shown_8 += &shown(world, &approval_id.get(), ' ', "").await?;
                            Val::from(shown_8)
                        }),
                    )
                    .await?,
                );
            }
            all_2
        });
        let on_sent = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._send_exec_approval_prompt.<locals>.build.<locals>.on_sent", &[], telegram_adapter_send_exec_approval_prompt_build_on_sent, vec![Param { name: "_msg", kind: "", default: None }], &[("approval_id", &approval_id), ("prompt", &prompt), ("self", &this)]);
        Ok(Val::tuple([
            world.get(&prompt.get(), "text").await?,
            call(
                world,
                "plugins.platforms.telegram.adapter:InlineKeyboardMarkup",
                Args::new([world
                    .call(&this.get(), "_rows_of_two", Args::new([buttons.clone()]))
                    .await?]),
            )
            .await?,
            on_sent.clone(),
        ]))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._send_exec_approval_prompt.<locals>.build.<locals>.on_sent`
fn telegram_adapter_send_exec_approval_prompt_build_on_sent(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let approval_id = locals.shared("approval_id");
        let prompt = locals.shared("prompt");
        let this = locals.shared("self");
        let new_1 = world.get(&prompt.get(), "session_key").await?;
        put_item(
            world,
            &world.get(&this.get(), "_approval_state").await?,
            &approval_id.get(),
            new_1,
        )
        .await?;
        if world
            .is_true(&world.get(&prompt.get(), "request_id").await?)
            .await?
        {
            let new_2 = world.get(&prompt.get(), "request_id").await?;
            put_item(
                world,
                &world.get(&this.get(), "_approval_request_ids").await?,
                &approval_id.get(),
                new_2,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_slash_confirm`
fn telegram_adapter_send_slash_confirm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.take("chat_id");
        let message = locals.shared("message");
        let session_key = locals.shared("session_key");
        let confirm_id = locals.shared("confirm_id");
        let metadata = locals.take("metadata");
        let build = world.closure(
            "plugins.platforms.telegram.adapter:TelegramAdapter.send_slash_confirm.<locals>.build",
            &[],
            telegram_adapter_send_slash_confirm_build,
            vec![],
            &[
                ("confirm_id", &confirm_id),
                ("message", &message),
                ("self", &this),
                ("session_key", &session_key),
            ],
        );
        world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_send_prompt",
                        Args::new([
                            text("send_slash_confirm"),
                            chat_id.clone(),
                            metadata.clone(),
                            build.clone(),
                        ])
                        .with(
                            "thread_id",
                            world
                                .call(
                                    &this.get(),
                                    "_metadata_thread_id",
                                    Args::new([metadata.clone()]),
                                )
                                .await?,
                        )
                        .with(
                            "reply_to_mode",
                            world.get(&this.get(), "_reply_to_mode").await?,
                        ),
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_slash_confirm.<locals>.build`
fn telegram_adapter_send_slash_confirm_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let confirm_id = locals.shared("confirm_id");
        let message = locals.shared("message");
        let this = locals.shared("self");
        let session_key = locals.shared("session_key");
        let keyboard = call(
            world,
            "plugins.platforms.telegram.adapter:InlineKeyboardMarkup",
            Args::new([list(vec![
                list(vec![
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                        Args::new([call(
                            world,
                            "plugins.platforms.telegram.adapter:t",
                            Args::new([text("platform.telegram.slash_confirm.approve_once")]),
                        )
                        .await?])
                        .with("callback_data", {
                            let mut shown_1 = String::new();
                            shown_1.push_str("sc:once:");
                            shown_1 += &shown(world, &confirm_id.get(), ' ', "").await?;
                            Val::from(shown_1)
                        }),
                    )
                    .await?,
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                        Args::new([call(
                            world,
                            "plugins.platforms.telegram.adapter:t",
                            Args::new([text("platform.telegram.slash_confirm.always_approve")]),
                        )
                        .await?])
                        .with("callback_data", {
                            let mut shown_2 = String::new();
                            shown_2.push_str("sc:always:");
                            shown_2 += &shown(world, &confirm_id.get(), ' ', "").await?;
                            Val::from(shown_2)
                        }),
                    )
                    .await?,
                ]),
                list(vec![
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                        Args::new([call(
                            world,
                            "plugins.platforms.telegram.adapter:t",
                            Args::new([text("platform.telegram.slash_confirm.cancel")]),
                        )
                        .await?])
                        .with("callback_data", {
                            let mut shown_3 = String::new();
                            shown_3.push_str("sc:cancel:");
                            shown_3 += &shown(world, &confirm_id.get(), ' ', "").await?;
                            Val::from(shown_3)
                        }),
                    )
                    .await?,
                ]),
            ])]),
        )
        .await?;
        let preview = world
            .call(
                &this.get(),
                "format_message",
                Args::new([world
                    .call(
                        &this.get(),
                        "_ea_fit",
                        Args::new([
                            message.get(),
                            op(
                                world,
                                Op::Sub,
                                &world.get(&this.get(), "MAX_MESSAGE_LENGTH").await?,
                                &call(
                                    world,
                                    "plugins.platforms.telegram.adapter:utf16_len",
                                    Args::new([world
                                        .call(
                                            &this.get(),
                                            "format_message",
                                            Args::new([text("...")]),
                                        )
                                        .await?]),
                                )
                                .await?,
                            )
                            .await?,
                        ])
                        .with("escape", world.get(&this.get(), "format_message").await?),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::tuple([preview.clone(), keyboard.clone(), world.closure("plugins.platforms.telegram.adapter:TelegramAdapter.send_slash_confirm.<locals>.build.<locals>.<lambda>", &[], telegram_adapter_send_slash_confirm_build_lambda, vec![Param { name: "msg", kind: "", default: None }], &[("confirm_id", &confirm_id), ("self", &this), ("session_key", &session_key)])]))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_slash_confirm.<locals>.build.<locals>.<lambda>`
fn telegram_adapter_send_slash_confirm_build_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let confirm_id = locals.shared("confirm_id");
        let this = locals.shared("self");
        let session_key = locals.shared("session_key");
        Ok(world
            .call(
                &world.get(&this.get(), "_slash_confirm_state").await?,
                "__setitem__",
                Args::new([confirm_id.get(), session_key.get()]),
            )
            .await?)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_clarify`
fn telegram_adapter_send_clarify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.take("chat_id");
        let question = locals.shared("question");
        let choices = locals.shared("choices");
        let clarify_id = locals.shared("clarify_id");
        let session_key = locals.shared("session_key");
        let metadata = locals.take("metadata");
        let build = world.closure(
            "plugins.platforms.telegram.adapter:TelegramAdapter.send_clarify.<locals>.build",
            &[],
            telegram_adapter_send_clarify_build,
            vec![],
            &[
                ("choices", &choices),
                ("clarify_id", &clarify_id),
                ("question", &question),
                ("self", &this),
                ("session_key", &session_key),
            ],
        );
        world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_send_prompt",
                        Args::new([
                            text("send_clarify"),
                            chat_id.clone(),
                            metadata.clone(),
                            build.clone(),
                        ])
                        .with(
                            "parse_mode",
                            world
                                .get(
                                    &world
                                        .look_up("plugins.platforms.telegram.adapter:ParseMode")
                                        .await?,
                                    "HTML",
                                )
                                .await?,
                        )
                        .with(
                            "thread_id",
                            world
                                .call(
                                    &this.get(),
                                    "_metadata_thread_id",
                                    Args::new([metadata.clone()]),
                                )
                                .await?,
                        ),
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_clarify.<locals>.build`
fn telegram_adapter_send_clarify_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let choices = locals.shared("choices");
        let clarify_id = locals.shared("clarify_id");
        let question = locals.shared("question");
        let this = locals.shared("self");
        let session_key = locals.shared("session_key");
        let mut text_ = {
            let mut shown_1 = String::new();
            shown_1.push_str("❓ ");
            shown_1 += &shown(
                world,
                &call(world, "html:escape", Args::new([question.get()])).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let mut keyboard = Val::None;
        if world.is_true(&choices.get()).await? {
            text_ = change(
                world,
                Op::Add,
                &text_,
                &op(
                    world,
                    Op::Add,
                    &text("\n\n"),
                    &world
                        .call(
                            &text("\n"),
                            "join",
                            Args::new([list({
                                let mut all_2 = Vec::new();
                                let mut each_3 = Each::of(
                                    world,
                                    &call(world, "builtins:enumerate", Args::new([choices.get()]))
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_4) = each_3.next(world).await? {
                                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                                    let i = part_5;
                                    let c = part_6;
                                    all_2.push({
                                        let mut shown_7 = String::new();
                                        shown_7 += &shown(
                                            world,
                                            &op(world, Op::Add, &i, &Val::Int(1)).await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_7.push_str(". ");
                                        shown_7 += &shown(
                                            world,
                                            &call(
                                                world,
                                                "html:escape",
                                                Args::new([call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([c.clone()]),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_7)
                                    });
                                }
                                all_2
                            })]),
                        )
                        .await?,
                )
                .await?,
            )
            .await?;
            let mut multi = Val::None;
            if world
                .is_true(&{
                    multi = call(
                        world,
                        "plugins.platforms.telegram.adapter:multi_prompt_extras",
                        Args::new([
                            this.get(),
                            clarify_id.get(),
                            call(world, "builtins:len", Args::new([choices.get()])).await?,
                        ]),
                    )
                    .await?;
                    multi.clone()
                })
                .await?
            {
                let [part_8, part_9] = unpack(
                    world,
                    &Val::tuple([
                        op(
                            world,
                            Op::Add,
                            &text_,
                            &item(world, &multi, &Val::Int(0)).await?,
                        )
                        .await?,
                        item(world, &multi, &Val::Int(1)).await?,
                    ]),
                )
                .await?;
                text_ = part_8;
                keyboard = part_9;
            } else {
                let rows = list({
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::new([
                                call(world, "builtins:len", Args::new([choices.get()])).await?
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let idx = thing_12;
                        all_10.push(list(vec![
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                                Args::new([call(
                                    world,
                                    "builtins:str",
                                    Args::new([op(world, Op::Add, &idx, &Val::Int(1)).await?]),
                                )
                                .await?])
                                .with("callback_data", {
                                    let mut shown_13 = String::new();
                                    shown_13.push_str("cl:");
                                    shown_13 += &shown(world, &clarify_id.get(), ' ', "").await?;
                                    shown_13.push_str(":");
                                    shown_13 += &shown(world, &idx, ' ', "").await?;
                                    Val::from(shown_13)
                                }),
                            )
                            .await?,
                        ]));
                    }
                    all_10
                });
                world
                    .call(
                        &rows,
                        "append",
                        Args::new([list(vec![
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                                Args::new([call(
                                    world,
                                    "plugins.platforms.telegram.adapter:t",
                                    Args::new([text("platform.telegram.prompt.other")]),
                                )
                                .await?])
                                .with("callback_data", {
                                    let mut shown_14 = String::new();
                                    shown_14.push_str("cl:");
                                    shown_14 += &shown(world, &clarify_id.get(), ' ', "").await?;
                                    shown_14.push_str(":other");
                                    Val::from(shown_14)
                                }),
                            )
                            .await?,
                        ])]),
                    )
                    .await?;
                keyboard = call(
                    world,
                    "plugins.platforms.telegram.adapter:InlineKeyboardMarkup",
                    Args::new([rows.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::tuple([text_.clone(), keyboard.clone(), world.closure("plugins.platforms.telegram.adapter:TelegramAdapter.send_clarify.<locals>.build.<locals>.<lambda>", &[], telegram_adapter_send_clarify_build_lambda, vec![Param { name: "msg", kind: "", default: None }], &[("clarify_id", &clarify_id), ("self", &this), ("session_key", &session_key)])]))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_clarify.<locals>.build.<locals>.<lambda>`
fn telegram_adapter_send_clarify_build_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let clarify_id = locals.shared("clarify_id");
        let this = locals.shared("self");
        let session_key = locals.shared("session_key");
        Ok(world
            .call(
                &world.get(&this.get(), "_clarify_state").await?,
                "__setitem__",
                Args::new([
                    clarify_id.get(),
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:ClarifyPrompt")
                                .await?,
                            "from_sent",
                            Args::new([session_key.get(), msg.clone()]),
                        )
                        .await?,
                ]),
            )
            .await?)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_model_picker`
fn telegram_adapter_send_model_picker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.shared("chat_id");
        let providers = locals.shared("providers");
        let current_model = locals.shared("current_model");
        let current_provider = locals.shared("current_provider");
        let session_key = locals.shared("session_key");
        let on_model_selected = locals.shared("on_model_selected");
        let metadata = locals.take("metadata");
        let build = world.closure(
            "plugins.platforms.telegram.adapter:TelegramAdapter.send_model_picker.<locals>.build",
            &[],
            telegram_adapter_send_model_picker_build,
            vec![],
            &[
                ("chat_id", &chat_id),
                ("current_model", &current_model),
                ("current_provider", &current_provider),
                ("on_model_selected", &on_model_selected),
                ("providers", &providers),
                ("self", &this),
                ("session_key", &session_key),
            ],
        );
        world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_send_prompt",
                        Args::new([
                            text("send_model_picker"),
                            chat_id.get(),
                            metadata.clone(),
                            build.clone(),
                        ])
                        .with(
                            "thread_id",
                            if world.is_true(&metadata).await? {
                                world
                                    .call(&metadata, "get", Args::new([text("thread_id")]))
                                    .await?
                            } else {
                                Val::None
                            },
                        )
                        .with(
                            "reply_to_mode",
                            world.get(&this.get(), "_reply_to_mode").await?,
                        ),
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_model_picker.<locals>.build`
fn telegram_adapter_send_model_picker_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat_id = locals.shared("chat_id");
        let current_model = locals.shared("current_model");
        let current_provider = locals.shared("current_provider");
        let on_model_selected = locals.shared("on_model_selected");
        let providers = locals.shared("providers");
        let this = locals.shared("self");
        let session_key = locals.shared("session_key");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &this.get(),
                    "_build_provider_keyboard",
                    Args::new([providers.get(), Val::Int(0)]),
                )
                .await?,
        )
        .await?;
        let keyboard = part_1;
        let provider_page_info = part_2;
        let text_ = world
            .call(
                &this.get(),
                "format_message",
                Args::new([world
                    .call(
                        &this.get(),
                        "_provider_list_text",
                        Args::new([
                            current_model.get(),
                            world
                                .call(
                                    &world
                                        .call(&this.get(), "_provider_get_label", Args::default())
                                        .await?,
                                    "__call__",
                                    Args::new([current_provider.get()]),
                                )
                                .await?,
                            provider_page_info.clone(),
                        ]),
                    )
                    .await?]),
            )
            .await?;
        let remember = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter.send_model_picker.<locals>.build.<locals>._remember", &[], telegram_adapter_send_model_picker_build_remember, vec![Param { name: "msg", kind: "", default: None }], &[("chat_id", &chat_id), ("current_model", &current_model), ("current_provider", &current_provider), ("on_model_selected", &on_model_selected), ("providers", &providers), ("self", &this), ("session_key", &session_key)]);
        Ok(Val::tuple([
            text_.clone(),
            keyboard.clone(),
            remember.clone(),
        ]))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_model_picker.<locals>.build.<locals>._remember`
fn telegram_adapter_send_model_picker_build_remember(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let chat_id = locals.shared("chat_id");
        let current_model = locals.shared("current_model");
        let current_provider = locals.shared("current_provider");
        let on_model_selected = locals.shared("on_model_selected");
        let providers = locals.shared("providers");
        let this = locals.shared("self");
        let session_key = locals.shared("session_key");
        let new_2 = {
            let new_1 = NewDict::default();
            new_1.put(text("msg_id"), world.get(&msg, "message_id").await?);
            new_1.put(text("providers"), providers.get());
            new_1.put(text("session_key"), session_key.get());
            new_1.put(text("on_model_selected"), on_model_selected.get());
            new_1.put(text("current_model"), current_model.get());
            new_1.put(text("current_provider"), current_provider.get());
            new_1.put(text("provider_page"), Val::Int(0));
            new_1.done()
        };
        put_item(
            world,
            &world.get(&this.get(), "_model_picker_state").await?,
            &call(world, "builtins:str", Args::new([chat_id.get()])).await?,
            new_2,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_choice_picker`
fn telegram_adapter_send_choice_picker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.shared("chat_id");
        let title = locals.shared("title");
        let choices = locals.shared("choices");
        let session_key = locals.shared("session_key");
        let on_choice_selected = locals.shared("on_choice_selected");
        let metadata = locals.take("metadata");
        let build = world.closure(
            "plugins.platforms.telegram.adapter:TelegramAdapter.send_choice_picker.<locals>.build",
            &[],
            telegram_adapter_send_choice_picker_build,
            vec![],
            &[
                ("chat_id", &chat_id),
                ("choices", &choices),
                ("on_choice_selected", &on_choice_selected),
                ("self", &this),
                ("session_key", &session_key),
                ("title", &title),
            ],
        );
        world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_send_prompt",
                        Args::new([
                            text("send_choice_picker"),
                            chat_id.get(),
                            metadata.clone(),
                            build.clone(),
                        ])
                        .with(
                            "thread_id",
                            if world.is_true(&metadata).await? {
                                world
                                    .call(&metadata, "get", Args::new([text("thread_id")]))
                                    .await?
                            } else {
                                Val::None
                            },
                        )
                        .with(
                            "reply_to_mode",
                            world.get(&this.get(), "_reply_to_mode").await?,
                        ),
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_choice_picker.<locals>.build`
fn telegram_adapter_send_choice_picker_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat_id = locals.shared("chat_id");
        let choices = locals.shared("choices");
        let on_choice_selected = locals.shared("on_choice_selected");
        let this = locals.shared("self");
        let session_key = locals.shared("session_key");
        let title = locals.shared("title");
        let buttons = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([choices.get()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let choice = part_4;
            let mut label = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_6 = world
                        .call(&choice, "get", Args::new([text("label")]))
                        .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        {
                            let first_5 = world
                                .call(&choice, "get", Args::new([text("value")]))
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        }
                    }
                }]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(&choice, "get", Args::new([text("is_current")]))
                        .await?,
                )
                .await?
            {
                label = {
                    let mut shown_7 = String::new();
                    shown_7.push_str("✓ ");
                    shown_7 += &shown(world, &label, ' ', "").await?;
                    Val::from(shown_7)
                };
            }
            world
                .call(
                    &buttons,
                    "append",
                    Args::new([call(
                        world,
                        "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                        Args::new([label.clone()]).with("callback_data", {
                            let mut shown_8 = String::new();
                            shown_8.push_str("cp:");
                            shown_8 += &shown(world, &i, ' ', "").await?;
                            Val::from(shown_8)
                        }),
                    )
                    .await?]),
                )
                .await?;
        }
        if !world.is_true(&buttons).await? {
            return call(
                world,
                "plugins.platforms.telegram.adapter:SendResult",
                Args::default()
                    .with("success", Val::Bool(false))
                    .with("error", text("No choices")),
            )
            .await;
        }
        let keyboard = call(
            world,
            "plugins.platforms.telegram.adapter:InlineKeyboardMarkup",
            Args::new([world
                .call(&this.get(), "_rows_of_two", Args::new([buttons.clone()]))
                .await?]),
        )
        .await?;
        let remember = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter.send_choice_picker.<locals>.build.<locals>._remember", &[], telegram_adapter_send_choice_picker_build_remember, vec![Param { name: "msg", kind: "", default: None }], &[("chat_id", &chat_id), ("choices", &choices), ("on_choice_selected", &on_choice_selected), ("self", &this), ("session_key", &session_key)]);
        Ok(Val::tuple([
            world
                .call(&this.get(), "format_message", Args::new([title.get()]))
                .await?,
            keyboard.clone(),
            remember.clone(),
        ]))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_choice_picker.<locals>.build.<locals>._remember`
fn telegram_adapter_send_choice_picker_build_remember(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let chat_id = locals.shared("chat_id");
        let choices = locals.shared("choices");
        let on_choice_selected = locals.shared("on_choice_selected");
        let this = locals.shared("self");
        let session_key = locals.shared("session_key");
        let new_2 = {
            let new_1 = NewDict::default();
            new_1.put(text("msg_id"), world.get(&msg, "message_id").await?);
            new_1.put(text("choices"), choices.get());
            new_1.put(text("session_key"), session_key.get());
            new_1.put(text("on_choice_selected"), on_choice_selected.get());
            new_1.done()
        };
        put_item(
            world,
            &world.get(&this.get(), "_choice_picker_state").await?,
            &call(world, "builtins:str", Args::new([chat_id.get()])).await?,
            new_2,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._handle_choice_picker_callback`
fn telegram_adapter_handle_choice_picker_callback(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let query = locals.take("query");
        let data = locals.take("data");
        let chat_id = locals.take("chat_id");
        let state = world
            .call(
                &world.get(&this, "_choice_picker_state").await?,
                "get",
                Args::new([chat_id.clone()]),
            )
            .await?;
        if !world.is_true(&state).await? {
            world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:answer_or_note",
                        Args::new([
                            this.clone(),
                            query.clone(),
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:_toast",
                                Args::new([text("platform.telegram.picker.expired_rerun")]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        let mut choice = Val::None;
        let mut done_1 = block(async {
            choice = item(
                world,
                &item(world, &state, &text("choices")).await?,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &data,
                        &slice(world, Val::Int(3), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    world
                        .wait(
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:answer_callback",
                                Args::new([
                                    query.clone(),
                                    call(
                                        world,
                                        "plugins.platforms.telegram.adapter:_toast",
                                        Args::new([text(
                                            "platform.telegram.picker.invalid_selection",
                                        )]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?;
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
        let callback = world
            .call(&state, "get", Args::new([text("on_choice_selected")]))
            .await?;
        if !world.is_true(&callback).await? {
            world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:answer_or_note",
                        Args::new([
                            this.clone(),
                            query.clone(),
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:_toast",
                                Args::new([text("platform.telegram.picker.expired")]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        let mut result_text = Val::None;
        let mut done_3 = block(async {
            result_text = world
                .wait(
                    world
                        .call(
                            &callback,
                            "__call__",
                            Args::new([
                                chat_id.clone(),
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_4 = world
                                            .call(&choice, "get", Args::new([text("value")]))
                                            .await?;
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "error",
                            Args::new([text("Choice picker selection failed: %s"), exc.clone()]),
                        )
                        .await?;
                    result_text = call(
                        world,
                        "plugins.platforms.telegram.adapter:t",
                        Args::new([text("platform.telegram.picker.apply_error")]).with(
                            "error",
                            call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        ),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .wait(
                world
                    .call(
                        &this,
                        "_edit_result_text",
                        Args::new([query.clone(), result_text.clone()]),
                    )
                    .await?,
            )
            .await?;
        world
            .wait(
                call(
                    world,
                    "plugins.platforms.telegram.adapter:answer_callback",
                    Args::new([query.clone()]),
                )
                .await?,
            )
            .await?;
        world
            .call(
                &world.get(&this, "_choice_picker_state").await?,
                "pop",
                Args::new([chat_id.clone(), Val::None]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._handle_model_picker_callback`
fn telegram_adapter_handle_model_picker_callback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let query = locals.take("query");
        let data = locals.take("data");
        let chat_id = locals.take("chat_id");
        let state = world
            .call(
                &world.get(&this, "_model_picker_state").await?,
                "get",
                Args::new([chat_id.clone()]),
            )
            .await?;
        if !world.is_true(&state).await? {
            world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:answer_or_note",
                        Args::new([
                            this.clone(),
                            query.clone(),
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:_toast",
                                Args::new([text("platform.telegram.picker.expired_model")]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        let get_label = world
            .call(&this, "_provider_get_label", Args::default())
            .await?;
        if world
            .is_true(
                &world
                    .call(&data, "startswith", Args::new([text("mp:")]))
                    .await?,
            )
            .await?
        {
            let provider_slug = item(
                world,
                &data,
                &slice(world, Val::Int(3), Val::None, Val::None).await?,
            )
            .await?;
            let provider = {
                let mut found_1 = None;
                let mut each_3 =
                    Each::of(world, &item(world, &state, &text("providers")).await?).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if !(equal(
                        world,
                        &item(world, &p, &text("slug")).await?,
                        &provider_slug,
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_1 = Some(p.clone());
                    break 'search_2;
                }
                match found_1 {
                    Some(found_1) => found_1,
                    None => Val::None,
                }
            };
            if !world.is_true(&provider).await? {
                world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:answer_callback",
                            Args::new([
                                query.clone(),
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:_toast",
                                    Args::new([text(
                                        "platform.telegram.picker.provider_not_found",
                                    )]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                return Ok(Val::None);
            }
            put_item(
                world,
                &state,
                &text("selected_provider"),
                provider_slug.clone(),
            )
            .await?;
            put_item(
                world,
                &state,
                &text("selected_provider_name"),
                world
                    .call(
                        &provider,
                        "get",
                        Args::new([text("name"), provider_slug.clone()]),
                    )
                    .await?,
            )
            .await?;
            put_item(
                world,
                &state,
                &text("model_list"),
                world
                    .call(&provider, "get", Args::new([text("models"), list(vec![])]))
                    .await?,
            )
            .await?;
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_picker_show_models",
                            Args::new([query.clone(), state.clone(), Val::Int(0)]),
                        )
                        .await?,
                )
                .await?;
        } else if world
            .is_true(
                &world
                    .call(&data, "startswith", Args::new([text("mg:")]))
                    .await?,
            )
            .await?
        {
            let page = world
                .wait(
                    world
                        .call(
                            &this,
                            "_parse_page",
                            Args::new([
                                query.clone(),
                                item(
                                    world,
                                    &data,
                                    &slice(world, Val::Int(3), Val::None, Val::None).await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
            if !page.is_none() {
                world
                    .wait(
                        world
                            .call(
                                &this,
                                "_picker_show_models",
                                Args::new([query.clone(), state.clone(), page.clone()]),
                            )
                            .await?,
                    )
                    .await?;
            }
        } else if world
            .is_true(
                &world
                    .call(&data, "startswith", Args::new([text("mpv:")]))
                    .await?,
            )
            .await?
        {
            let page = world
                .wait(
                    world
                        .call(
                            &this,
                            "_parse_page",
                            Args::new([
                                query.clone(),
                                item(
                                    world,
                                    &data,
                                    &slice(world, Val::Int(4), Val::None, Val::None).await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
            if !page.is_none() {
                put_item(world, &state, &text("provider_page"), page.clone()).await?;
                world
                    .wait(
                        world
                            .call(
                                &this,
                                "_picker_show_providers",
                                Args::new([
                                    query.clone(),
                                    state.clone(),
                                    page.clone(),
                                    get_label.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
            }
        } else if world
            .is_true(
                &world
                    .call(&data, "startswith", Args::new([text("mc:")]))
                    .await?,
            )
            .await?
        {
            let sel = world
                .wait(
                    world
                        .call(
                            &this,
                            "_picker_selection",
                            Args::new([
                                query.clone(),
                                state.clone(),
                                item(
                                    world,
                                    &data,
                                    &slice(world, Val::Int(3), Val::None, Val::None).await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
            if !sel.is_none() {
                let [part_5, part_6, part_7, part_8] = unpack(world, &sel).await?;
                let _idx = part_5;
                let model_id = part_6;
                let provider_slug = part_7;
                let callback = part_8;
                world
                    .wait(
                        world
                            .call(
                                &this,
                                "_picker_switch",
                                Args::new([
                                    query.clone(),
                                    chat_id.clone(),
                                    model_id.clone(),
                                    provider_slug.clone(),
                                    callback.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
            }
        } else if world
            .is_true(
                &world
                    .call(&data, "startswith", Args::new([text("mm:")]))
                    .await?,
            )
            .await?
        {
            let sel = world
                .wait(
                    world
                        .call(
                            &this,
                            "_picker_selection",
                            Args::new([
                                query.clone(),
                                state.clone(),
                                item(
                                    world,
                                    &data,
                                    &slice(world, Val::Int(3), Val::None, Val::None).await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
            if sel.is_none() {
                return Ok(Val::None);
            }
            let [part_9, part_10, part_11, part_12] = unpack(world, &sel).await?;
            let idx = part_9;
            let model_id = part_10;
            let provider_slug = part_11;
            let callback = part_12;
            let mut warning = Val::None;
            let mut done_13 = block(async {
                let combined_selection_warning = world
                    .look_up("hermes_cli.model_selection_guards:combined_selection_warning")
                    .await?;
                warning = world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([combined_selection_warning.clone(), model_id.clone()])
                                .with("provider", provider_slug.clone()),
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_14) = &done_13 {
                let error_14 = error_14.clone();
                if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                    done_13 = block(async {
                        warning = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_13? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !warning.is_none() {
                let keyboard = call(
                    world,
                    "plugins.platforms.telegram.adapter:InlineKeyboardMarkup",
                    Args::new([list(vec![
                        list(vec![
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:InlineKeyboardButton",
                                Args::new([call(
                                    world,
                                    "plugins.platforms.telegram.adapter:t",
                                    Args::new([text("platform.telegram.picker.switch_anyway")]),
                                )
                                .await?])
                                .with("callback_data", {
                                    let mut shown_15 = String::new();
                                    shown_15.push_str("mc:");
                                    shown_15 += &shown(world, &idx, ' ', "").await?;
                                    Val::from(shown_15)
                                }),
                            )
                            .await?,
                        ]),
                        world
                            .call(&this, "_picker_back_cancel_row", Args::default())
                            .await?,
                    ])]),
                )
                .await?;
                world
                    .wait(
                        world
                            .call(
                                &this,
                                "_picker_edit",
                                Args::new([
                                    query.clone(),
                                    {
                                        let mut shown_16 = String::new();
                                        shown_16.push_str("⚠ *");
                                        shown_16 += &shown(
                                            world,
                                            &world.get(&warning, "title").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_16.push_str("*\n\n");
                                        shown_16 += &shown(
                                            world,
                                            &world.get(&warning, "message").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_16)
                                    },
                                    keyboard.clone(),
                                ])
                                .with(
                                    "toast",
                                    call(
                                        world,
                                        "plugins.platforms.telegram.adapter:_toast",
                                        Args::new([text(
                                            "platform.telegram.picker.confirm_selection",
                                        )]),
                                    )
                                    .await?,
                                ),
                            )
                            .await?,
                    )
                    .await?;
                return Ok(Val::None);
            }
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_picker_switch",
                            Args::new([
                                query.clone(),
                                chat_id.clone(),
                                model_id.clone(),
                                provider_slug.clone(),
                                callback.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
        } else if world
            .is_true(
                &world
                    .call(&data, "startswith", Args::new([text("mpg:")]))
                    .await?,
            )
            .await?
        {
            let group_id = item(
                world,
                &data,
                &slice(world, Val::Int(4), Val::None, Val::None).await?,
            )
            .await?;
            let mut label = Val::None;
            let mut member_slugs = Val::None;
            let mut done_17 = block(async {
                let provider_groups = world
                    .look_up("hermes_cli.models_catalog_static:PROVIDER_GROUPS")
                    .await?;
                let [part_18, part_19, part_20] = unpack(
                    world,
                    &world
                        .call(
                            &provider_groups,
                            "get",
                            Args::new([
                                group_id.clone(),
                                Val::tuple([text(""), text(""), list(vec![])]),
                            ]),
                        )
                        .await?,
                )
                .await?;
                label = part_18;
                let _desc = part_19;
                member_slugs = part_20;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_21) = &done_17 {
                let error_21 = error_21.clone();
                if takes(world, &error_21, &world.name("builtins:Exception")?).await? {
                    done_17 = block(async {
                        let [part_22, part_23] =
                            unpack(world, &Val::tuple([text(""), list(vec![])])).await?;
                        label = part_22;
                        member_slugs = part_23;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_17? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let by_slug = {
                let new_24 = NewDict::default();
                let mut each_25 =
                    Each::of(world, &item(world, &state, &text("providers")).await?).await?;
                while let Some(thing_26) = each_25.next(world).await? {
                    let p = thing_26;
                    new_24.put(
                        world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([item(world, &p, &text("slug")).await?]),
                                )
                                .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        p.clone(),
                    );
                }
                new_24.done()
            };
            let members = list({
                let mut all_27 = Vec::new();
                let mut each_28 = Each::of(world, &member_slugs).await?;
                while let Some(thing_29) = each_28.next(world).await? {
                    let m = thing_29;
                    if !(contains(world, &by_slug, &m).await?) {
                        continue;
                    }
                    all_27.push(item(world, &by_slug, &m).await?);
                }
                all_27
            });
            if !world.is_true(&members).await? {
                world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:answer_callback",
                            Args::new([
                                query.clone(),
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:_toast",
                                    Args::new([text("platform.telegram.picker.group_not_found")]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                return Ok(Val::None);
            }
            let rows = world
                .call(
                    &this,
                    "_rows_of_two",
                    Args::new([list({
                        let mut all_30 = Vec::new();
                        let mut each_31 = Each::of(world, &members).await?;
                        while let Some(thing_32) = each_31.next(world).await? {
                            let p = thing_32;
                            all_30.push(
                                world
                                    .call(&this, "_provider_button", Args::new([p.clone()]))
                                    .await?,
                            );
                        }
                        all_30
                    })]),
                )
                .await?;
            world
                .call(
                    &rows,
                    "append",
                    Args::new([world
                        .call(&this, "_picker_back_cancel_row", Args::default())
                        .await?]),
                )
                .await?;
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_picker_edit",
                            Args::new([
                                query.clone(),
                                {
                                    let mut shown_33 = String::new();
                                    shown_33.push_str("⚙ *");
                                    shown_33 += &shown(
                                        world,
                                        &call(
                                            world,
                                            "plugins.platforms.telegram.adapter:t",
                                            Args::new([text("platform.telegram.picker.title")]),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_33.push_str("*\n\n");
                                    shown_33 +=
                                        &shown(
                                            world,
                                            &call(
                                                world,
                                                "plugins.platforms.telegram.adapter:t",
                                                Args::new([text(
                                                    "platform.telegram.picker.provider_family",
                                                )])
                                                .with("family", {
                                                    let mut shown_34 = String::new();
                                                    shown_34.push_str("*");
                                                    shown_34 += &shown(
                                                        world,
                                                        &{
                                                            let first_35 = label.clone();
                                                            if world.is_true(&first_35).await? {
                                                                first_35
                                                            } else {
                                                                group_id.clone()
                                                            }
                                                        },
                                                        ' ',
                                                        "",
                                                    )
                                                    .await?;
                                                    shown_34.push_str("*");
                                                    Val::from(shown_34)
                                                }),
                                            )
                                            .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                    shown_33.push_str("\n\n");
                                    shown_33 += &shown(
                                        world,
                                        &call(
                                            world,
                                            "plugins.platforms.telegram.adapter:t",
                                            Args::new([text(
                                                "platform.telegram.picker.select_provider",
                                            )]),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_33)
                                },
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:InlineKeyboardMarkup",
                                    Args::new([rows.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
        } else if equal(world, &data, &text("mb")).await? {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_picker_show_providers",
                            Args::new([
                                query.clone(),
                                state.clone(),
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([{
                                        let first_36 = world
                                            .call(
                                                &state,
                                                "get",
                                                Args::new([text("provider_page"), Val::Int(0)]),
                                            )
                                            .await?;
                                        if world.is_true(&first_36).await? {
                                            first_36
                                        } else {
                                            Val::Int(0)
                                        }
                                    }]),
                                )
                                .await?,
                                get_label.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
        } else if equal(world, &data, &text("mx")).await? {
            world
                .call(
                    &world.get(&this, "_model_picker_state").await?,
                    "pop",
                    Args::new([chat_id.clone(), Val::None]),
                )
                .await?;
            world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:answer_callback",
                        Args::new([query.clone()]),
                    )
                    .await?,
                )
                .await?;
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_edit_result_text",
                            Args::new([
                                query.clone(),
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:t",
                                    Args::new([text("platform.telegram.picker.cancelled")]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
        } else {
            world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:answer_callback",
                        Args::new([query.clone()]),
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._handle_inline_query`
fn telegram_adapter_handle_inline_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let update = locals.take("update");
        let inline_query = call(
            world,
            "builtins:getattr",
            Args::new([update.clone(), text("inline_query"), Val::None]),
        )
        .await?;
        if inline_query.is_none() {
            return Ok(Val::None);
        }
        let from_user = call(
            world,
            "builtins:getattr",
            Args::new([inline_query.clone(), text("from_user"), Val::None]),
        )
        .await?;
        let user_id = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = call(
                            world,
                            "builtins:getattr",
                            Args::new([from_user.clone(), text("id"), text("")]),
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
                "strip",
                Args::default(),
            )
            .await?;
        let mut authorized = Val::None;
        let mut done_2 = block(async {
            authorized = {
                let first_4 = call(world, "builtins:bool", Args::new([user_id.clone()])).await?;
                if world.is_true(&first_4).await? {
                    {
                        let first_3 = world
                            .wait(
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:authorization_ready",
                                    Args::new([this.clone()]),
                                )
                                .await?,
                            )
                            .await?;
                        if world.is_true(&first_3).await? {
                            world
                                .call(
                                    &this,
                                    "_is_callback_user_authorized",
                                    Args::new([user_id.clone()])
                                        .with("chat_id", user_id.clone())
                                        .with("chat_type", text("private"))
                                        .with(
                                            "user_name",
                                            call(
                                                world,
                                                "builtins:getattr",
                                                Args::new([
                                                    from_user.clone(),
                                                    text("username"),
                                                    Val::None,
                                                ]),
                                            )
                                            .await?,
                                        ),
                                )
                                .await?
                        } else {
                            first_3
                        }
                    }
                } else {
                    first_4
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_2 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] inline picker auth check failed"),
                                world.get(&this, "name").await?,
                            ])
                            .with("exc_info", error_5.clone()),
                        )
                        .await?;
                    authorized = Val::Bool(false);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&authorized).await? {
            let mut done_6 = block(async {
                let deny_cache = world
                    .look_up("plugins.platforms.telegram.inline_picker:CACHE_TIME_SECONDS")
                    .await?;
                world.call(&this, "_accept_update", Args::default()).await?;
                world
                    .wait(
                        world
                            .call(
                                &inline_query,
                                "answer",
                                Args::new([list(vec![])])
                                    .with("cache_time", deny_cache.clone())
                                    .with("is_personal", Val::Bool(true)),
                            )
                            .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_6 = block(async {
                        world
                            .call(&this, "_fail_update_preparation", Args::default())
                            .await?;
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.telegram.adapter:logger")
                                    .await?,
                                "debug",
                                Args::new([
                                    text("[%s] inline picker empty answer failed"),
                                    world.get(&this, "name").await?,
                                ])
                                .with("exc_info", error_7.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(Val::None);
        }
        let mut done_8 = block(async {
            let inlinequeryresultarticle =
                world.look_up("telegram:InlineQueryResultArticle").await?;
            let inputtextmessagecontent = world.look_up("telegram:InputTextMessageContent").await?;
            let cache = world
                .look_up("plugins.platforms.telegram.inline_picker:CACHE_TIME_SECONDS")
                .await?;
            let build_inline_results = world
                .look_up("plugins.platforms.telegram.inline_picker:build_inline_results")
                .await?;
            let [part_11, part_12] = unpack(
                world,
                &world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([build_inline_results.clone(), {
                                let first_9 = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([inline_query.clone(), text("query"), text("")]),
                                )
                                .await?;
                                if world.is_true(&first_9).await? {
                                    first_9
                                } else {
                                    text("")
                                }
                            }])
                            .with("offset", {
                                let first_10 = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([inline_query.clone(), text("offset"), text("")]),
                                )
                                .await?;
                                if world.is_true(&first_10).await? {
                                    first_10
                                } else {
                                    text("")
                                }
                            }),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?;
            let results = part_11;
            let next_offset = part_12;
            let articles = list({
                let mut all_13 = Vec::new();
                let mut each_14 = Each::of(world, &results).await?;
                while let Some(thing_15) = each_14.next(world).await? {
                    let r = thing_15;
                    all_13.push(
                        world
                            .call(
                                &inlinequeryresultarticle,
                                "__call__",
                                Args::default()
                                    .with("id", item(world, &r, &text("id")).await?)
                                    .with("title", item(world, &r, &text("title")).await?)
                                    .with(
                                        "description",
                                        item(world, &r, &text("description")).await?,
                                    )
                                    .with(
                                        "input_message_content",
                                        world
                                            .call(
                                                &inputtextmessagecontent,
                                                "__call__",
                                                Args::new([
                                                    item(world, &r, &text("message_text")).await?
                                                ]),
                                            )
                                            .await?,
                                    ),
                            )
                            .await?,
                    );
                }
                all_13
            });
            world.call(&this, "_accept_update", Args::default()).await?;
            world
                .wait(
                    world
                        .call(
                            &inline_query,
                            "answer",
                            Args::new([articles.clone()])
                                .with("cache_time", cache.clone())
                                .with("is_personal", Val::Bool(true))
                                .with("next_offset", next_offset.clone()),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_16) = &done_8 {
            let error_16 = error_16.clone();
            if takes(world, &error_16, &world.name("builtins:Exception")?).await? {
                done_8 = block(async {
                    world
                        .call(&this, "_fail_update_preparation", Args::default())
                        .await?;
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] inline picker answer failed"),
                                world.get(&this, "name").await?,
                            ])
                            .with("exc_info", error_16.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._handle_callback_query`
fn telegram_adapter_handle_callback_query(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let update = locals.take("update");
        let mut query = world.get(&update, "callback_query").await?;
        if !world.is_true(&query).await? {
            return Ok(Val::None);
        }
        world.call(&this, "_accept_update", Args::default()).await?;
        query = world
            .call(
                &world.get(&this, "_dm_prompt_index").await?,
                "track",
                Args::new([query.clone(), world.get(&this, "_bot").await?]),
            )
            .await?;
        let data = {
            let first_1 = world.get(&query, "data").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        let cb = world
            .call(&this, "_callback_ctx", Args::new([query.clone()]))
            .await?;
        let mut handler = Val::None;
        let mut chat_id = Val::None;
        let mut state = Val::None;
        let mut tapped = Val::None;
        let mut each_2 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    Val::tuple([
                        text("mp:"),
                        text("mpg:"),
                        text("mpv:"),
                        text("mm:"),
                        text("mc:"),
                        text("mb"),
                        text("mx"),
                        text("mg:"),
                    ]),
                    world.get(&this, "_handle_model_picker_callback").await?,
                    text("_model_picker_state"),
                ]),
                Val::tuple([
                    Val::tuple([text("cp:")]),
                    world.get(&this, "_handle_choice_picker_callback").await?,
                    text("_choice_picker_state"),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
            let prefixes = part_4;
            handler = part_5;
            let states = part_6;
            if world
                .is_true(
                    &world
                        .call(&data, "startswith", Args::new([prefixes.clone()]))
                        .await?,
                )
                .await?
            {
                if world.get(&query, "message").await?.is_none() {
                    world
                        .wait(
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:answer_callback",
                                Args::new([
                                    query.clone(),
                                    call(
                                        world,
                                        "plugins.platforms.telegram.adapter:_toast",
                                        Args::new([text("platform.telegram.picker.expired_rerun")]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                    return Ok(Val::None);
                }
                chat_id = call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&query, "message.chat_id").await?]),
                )
                .await?;
                state = {
                    let first_7 = world
                        .call(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([this.clone(), states.clone()]),
                            )
                            .await?,
                            "get",
                            Args::new([chat_id.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        NewDict::default().done()
                    }
                };
                if world
                    .is_true(
                        &world
                            .wait(
                                world
                                    .call(
                                        &this,
                                        "_callback_authorized",
                                        Args::new([
                                            query.clone(),
                                            cb.clone(),
                                            call(
                                                world,
                                                "plugins.platforms.telegram.adapter:_unauthorized",
                                                Args::default(),
                                            )
                                            .await?,
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?,
                    )
                    .await?
                {
                    tapped = call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world.get(&query, "message").await?,
                            text("message_id"),
                            Val::None,
                        ]),
                    )
                    .await?;
                    if world.is_true(&state).await?
                        && (!contains(
                            world,
                            &Val::tuple([
                                world
                                    .call(&state, "get", Args::new([text("msg_id")]))
                                    .await?,
                                tapped.clone(),
                            ]),
                            &Val::None,
                        )
                        .await?)
                        && (!equal(
                            world,
                            &call(
                                world,
                                "builtins:str",
                                Args::new([item(world, &state, &text("msg_id")).await?]),
                            )
                            .await?,
                            &call(world, "builtins:str", Args::new([tapped.clone()])).await?,
                        )
                        .await?)
                    {
                        world
                            .wait(
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:answer_or_note",
                                    Args::new([
                                        this.clone(),
                                        query.clone(),
                                        call(
                                            world,
                                            "plugins.platforms.telegram.adapter:_toast",
                                            Args::new([text(
                                                "platform.telegram.picker.expired_rerun",
                                            )]),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await?;
                        return Ok(Val::None);
                    }
                    if !(world
                        .is_true(
                            &world
                                .wait(
                                    call(
                                        world,
                                        "plugins.platforms.telegram.adapter:refuse_tap",
                                        Args::new([
                                            query.clone(),
                                            call(
                                                world,
                                                "plugins.platforms.telegram.adapter:picker_refusal",
                                                Args::new([
                                                    {
                                                        let first_8 = world
                                                            .call(
                                                                &state,
                                                                "get",
                                                                Args::new([text(
                                                                    "on_model_selected",
                                                                )]),
                                                            )
                                                            .await?;
                                                        if world.is_true(&first_8).await? {
                                                            first_8
                                                        } else {
                                                            world
                                                                .call(
                                                                    &state,
                                                                    "get",
                                                                    Args::new([text(
                                                                        "on_choice_selected",
                                                                    )]),
                                                                )
                                                                .await?
                                                        }
                                                    },
                                                    world.get(&query, "from_user.id").await?,
                                                ])
                                                .with(
                                                    "extra",
                                                    world.get(&this, "config.extra").await?,
                                                ),
                                            )
                                            .await?,
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?,
                        )
                        .await?)
                    {
                        world
                            .wait(
                                world
                                    .call(
                                        &handler,
                                        "__call__",
                                        Args::new([query.clone(), data.clone(), chat_id.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                    }
                }
                return Ok(Val::None);
            }
        }
        let mut each_9 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("gt:"),
                    world.get(&this, "_handle_gmail_triage_callback").await?,
                    Val::Bool(false),
                ]),
                Val::tuple([
                    text("ea:"),
                    world.get(&this, "_handle_exec_approval_callback").await?,
                    Val::Bool(true),
                ]),
                Val::tuple([
                    text("sc:"),
                    world.get(&this, "_handle_slash_confirm_callback").await?,
                    Val::Bool(true),
                ]),
                Val::tuple([
                    text("cl:"),
                    world.get(&this, "_handle_clarify_callback").await?,
                    Val::Bool(true),
                ]),
                Val::tuple([
                    text("update_prompt:"),
                    world.get(&this, "_handle_update_prompt_callback").await?,
                    Val::Bool(true),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let [part_11, part_12, part_13] = unpack(world, &thing_10).await?;
            let prefix = part_11;
            handler = part_12;
            let needs_card = part_13;
            if world
                .is_true(
                    &world
                        .call(&data, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                if world.is_true(&needs_card).await?
                    && (world.get(&query, "message").await?.is_none())
                {
                    world
                        .wait(
                            call(
                                world,
                                "plugins.platforms.telegram.adapter:answer_callback",
                                Args::new([
                                    query.clone(),
                                    call(
                                        world,
                                        "plugins.platforms.telegram.adapter:_toast",
                                        Args::new([text(
                                            "platform.telegram.slash_confirm.already_resolved",
                                        )]),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                } else {
                    world
                        .wait(
                            world
                                .call(
                                    &handler,
                                    "__call__",
                                    Args::new([query.clone(), data.clone(), cb.clone()]),
                                )
                                .await?,
                        )
                        .await?;
                }
                return Ok(Val::None);
            }
        }
        world
            .call(
                &world
                    .look_up("plugins.platforms.telegram.adapter:logger")
                    .await?,
                "debug",
                Args::new([
                    text("[%s] unhandled callback query (data=%r)"),
                    world.get(&this, "name").await?,
                    item(
                        world,
                        &data,
                        &slice(world, Val::None, Val::Int(64), Val::None).await?,
                    )
                    .await?,
                ]),
            )
            .await?;
        world
            .wait(
                call(
                    world,
                    "plugins.platforms.telegram.adapter:answer_callback",
                    Args::new([query.clone()]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_voice`
fn telegram_adapter_send_voice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.shared("chat_id");
        let mut audio_path = locals.take("audio_path");
        let caption = locals.shared("caption");
        let reply_to = locals.shared("reply_to");
        let metadata = locals.shared("metadata");
        let kwargs = locals.shared("kwargs");
        if !(world
            .is_true(&world.get(&this.get(), "_bot").await?)
            .await?)
        {
            return call(
                world,
                "plugins.platforms.telegram.adapter:SendResult",
                Args::default()
                    .with("success", Val::Bool(false))
                    .with("error", text("Not connected")),
            )
            .await;
        }
        let mut transcoded_voice_path = Val::None;
        let source_path = Shared::of(audio_path.clone());
        let mut done_1 = block(async {
if !(world.is_true(&call(world, "posixpath:exists", Args::new([audio_path.clone()])).await?).await?) {
return Ok(Flow::Return(call(world, "plugins.platforms.telegram.adapter:SendResult", Args::default().with("success", Val::Bool(false)).with("error", world.call(&this.get(), "_missing_media_path_error", Args::new([text("Audio"), audio_path.clone()])).await?)).await?));
}
if world.is_true(&world.call(&kwargs.get(), "get", Args::new([text("is_voice")])).await?).await? && (!contains(world, &Val::tuple([text(".ogg"), text(".opus")]), &world.call(&item(world, &call(world, "posixpath:splitext", Args::new([audio_path.clone()])).await?, &Val::Int(1)).await?, "lower", Args::default()).await?).await?) {
let transcode_to_ogg_opus = world.look_up("gateway.platforms.base:transcode_to_ogg_opus").await?;
transcoded_voice_path = world.wait(call(world, "asyncio:to_thread", Args::new([transcode_to_ogg_opus.clone(), audio_path.clone()])).await?).await?;
if world.is_true(&transcoded_voice_path).await? {
audio_path = transcoded_voice_path.clone();
}
else {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] voice transcode unavailable for %s — sending original format (install ffmpeg for voice bubbles)"), world.get(&this.get(), "name").await?, call(world, "posixpath:basename", Args::new([audio_path.clone()])).await?])).await?;
}
}
let duration_secs = world.wait(call(world, "asyncio:to_thread", Args::new([world.look_up("plugins.platforms.telegram.adapter:_probe_voice_duration_seconds").await?, audio_path.clone()])).await?).await?;
let mut msg = Val::None;
let scope_2 = call(world, "builtins:open", Args::new([audio_path.clone(), text("rb")])).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let audio_file = entered_4;
let ext = world.call(&item(world, &call(world, "posixpath:splitext", Args::new([audio_path.clone()])).await?, &Val::Int(1)).await?, "lower", Args::default()).await?;
if contains(world, &set(world, vec![text(".ogg"), text(".opus")]).await?, &ext).await? {
msg = world.wait(world.call(&this.get(), "_send_voice_bubble", Args::new([audio_file.clone(), chat_id.get(), reply_to.get(), metadata.get(), caption.get(), duration_secs.clone()])).await?).await?;
} else if contains(world, &set(world, vec![text(".mp3"), text(".m4a")]).await?, &ext).await? {
let player = world.wait(call(world, "asyncio:to_thread", Args::new([world.look_up("plugins.platforms.telegram.adapter:audio_player_fields").await?, audio_path.clone()])).await?).await?;
let cover_path = world.call(&player, "pop", Args::new([text("thumbnail_path"), Val::None])).await?;
if world.is_true(&cover_path).await? {
put_item(world, &player, &text("thumbnail"), cover_path.clone()).await?;
}
let done_5 = block(async {
msg = world.wait(world.call(&this.get(), "_send_voice_bubble", Args::new([audio_file.clone(), chat_id.get(), reply_to.get(), metadata.get(), caption.get(), duration_secs.clone()]).with("send_fn", world.get(&this.get(), "_bot.send_audio").await?).with("media_key", text("audio")).all_named(&player, world).await?).await?).await?;
Ok(Flow::Next)
}).await;
let end_6 = block(async {
if world.is_true(&cover_path).await? {
let scope_7 = call(world, "contextlib:suppress", Args::new([world.name("builtins:OSError")?])).await?;
enter(world, &scope_7).await?;
let done_8 = block(async {
call(world, "os:unlink", Args::new([cover_path.clone()])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_7, done_8).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
Ok(Flow::Next)
}).await?;
match end_6 {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
match done_5? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
else {
return Ok(Flow::Return(world.wait(world.call(&this.get(), "send_document", Args::default().with("chat_id", chat_id.get()).with("file_path", audio_path.clone()).with("caption", caption.get()).with("reply_to", reply_to.get()).with("metadata", metadata.get())).await?).await?));
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
return Ok(Flow::Return(call(world, "plugins.platforms.telegram.adapter:SendResult", Args::default().with("success", Val::Bool(true)).with("message_id", call(world, "builtins:str", Args::new([world.get(&msg, "message_id").await?])).await?)).await?));
}).await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_9.clone());
                done_1 = block(async {
let mut recovered = Val::None;
if world.is_true(&{ recovered = { let first_11 = world.wait(world.call(&this.get(), "_media_flood_recover", Args::new([e.clone(), chat_id.get(), world.closure("plugins.platforms.telegram.adapter:TelegramAdapter.send_voice.<locals>.<lambda>", &[], telegram_adapter_send_voice_lambda, vec![Param { name: "p", kind: "", default: None }], &[("caption", &caption), ("chat_id", &chat_id), ("kwargs", &kwargs), ("metadata", &metadata), ("reply_to", &reply_to), ("self", &this), ("source_path", &source_path)]), { let mut shown_12 = String::new();
shown_12.push_str("voice ");
shown_12 += &shown(world, &call(world, "posixpath:basename", Args::new([source_path.get()])).await?, ' ', "").await?;
Val::from(shown_12) }, source_path.get(), metadata.get()])).await?).await?;
if world.is_true(&first_11).await? { first_11 } else { call(world, "plugins.platforms.telegram.adapter:_unconfirmed", Args::new([e.clone(), { let mut shown_10 = String::new();
shown_10.push_str("voice ");
shown_10 += &shown(world, &call(world, "posixpath:basename", Args::new([source_path.get()])).await?, ' ', "").await?;
Val::from(shown_10) }])).await? } }; recovered.clone() }).await? {
return Ok(Flow::Return(recovered.clone()));
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "error", Args::new([text("[%s] Failed to send Telegram voice/audio, falling back to base adapter: %s"), world.get(&this.get(), "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?]).with("exc_info", error_9.clone())).await?;
return Ok(Flow::Return(world.wait(world.call(&call(world, "builtins:super", Args::new([world.class_value("plugins.platforms.telegram.adapter:TelegramAdapter"), this.get()])).await?, "send_voice", Args::new([chat_id.get(), audio_path.clone(), caption.get(), reply_to.get()]).with("metadata", metadata.get())).await?).await?));
}).await;
            }
        }
        let end_13 = block(async {
            if world.is_true(&transcoded_voice_path).await? {
                let scope_14 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_14).await?;
                let done_15 = block(async {
                    call(
                        world,
                        "os:unlink",
                        Args::new([transcoded_voice_path.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_14, done_15).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_13 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_voice.<locals>.<lambda>`
fn telegram_adapter_send_voice_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let p = locals.take("p");
        let caption = locals.shared("caption");
        let chat_id = locals.shared("chat_id");
        let kwargs = locals.shared("kwargs");
        let metadata = locals.shared("metadata");
        let reply_to = locals.shared("reply_to");
        let this = locals.shared("self");
        let source_path = locals.shared("source_path");
        Ok(world
            .call(
                &this.get(),
                "send_voice",
                Args::new([
                    chat_id.get(),
                    {
                        let first_1 = p.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            source_path.get()
                        }
                    },
                    caption.get(),
                    reply_to.get(),
                    metadata.get(),
                ])
                .all_named(&kwargs.get(), world)
                .await?,
            )
            .await?)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_multiple_images`
fn telegram_adapter_send_multiple_images(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.take("chat_id");
        let images = locals.take("images");
        let metadata = locals.take("metadata");
        let human_delay = locals.take("human_delay");
        if !(world
            .is_true(&world.get(&this.get(), "_bot").await?)
            .await?)
        {
            return call(
                world,
                "plugins.platforms.telegram.adapter:SendResult",
                Args::default()
                    .with("success", Val::Bool(false))
                    .with("error", text("Not connected")),
            )
            .await;
        }
        if !world.is_true(&images).await? {
            return call(
                world,
                "plugins.platforms.telegram.adapter:SendResult",
                Args::default()
                    .with("success", Val::Bool(false))
                    .with("error", text("no images to send")),
            )
            .await;
        }
        let mut done_1 = block(async {
            let _inputmediaphoto = world.look_up("telegram:InputMediaPhoto").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] InputMediaPhoto unavailable, falling back to per-image send: %s"), world.get(&this.get(), "name").await?, exc.clone()])).await?;
return Ok(Flow::Return(world.wait(world.call(&call(world, "builtins:super", Args::new([world.class_value("plugins.platforms.telegram.adapter:TelegramAdapter"), this.get()])).await?, "send_multiple_images", Args::new([chat_id.clone(), images.clone(), metadata.clone(), human_delay.clone()])).await?).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let is_anim = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter.send_multiple_images.<locals>.<lambda>", &[], telegram_adapter_send_multiple_images_lambda, vec![Param { name: "url", kind: "", default: None }], &[("self", &this)]);
        let animations = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &images).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let img = thing_5;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &is_anim,
                                "__call__",
                                Args::new([item(world, &img, &Val::Int(0)).await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_3.push(img.clone());
            }
            all_3
        });
        let photos = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &images).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let img = thing_8;
                if !(!(world
                    .is_true(
                        &world
                            .call(
                                &is_anim,
                                "__call__",
                                Args::new([item(world, &img, &Val::Int(0)).await?]),
                            )
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_6.push(img.clone());
            }
            all_6
        });
        let send_animations = world
            .look_up("plugins.platforms.telegram.telegram_album:send_animations")
            .await?;
        let send_photo_album = world
            .look_up("plugins.platforms.telegram.telegram_album:send_photo_album")
            .await?;
        let [part_9, part_10, part_11] = unpack(
            world,
            &world
                .wait(
                    world
                        .call(
                            &send_animations,
                            "__call__",
                            Args::new([
                                this.get(),
                                chat_id.clone(),
                                animations.clone(),
                                metadata.clone(),
                                human_delay.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?,
        )
        .await?;
        let delivered = part_9;
        let ambiguous = part_10;
        let linked = part_11;
        if !world.is_true(&photos).await? {
            return call(
                world,
                "plugins.platforms.telegram.adapter:SendResult",
                Args::default()
                    .with("success", delivered.clone())
                    .with(
                        "error",
                        if world.is_true(&delivered).await? {
                            Val::None
                        } else {
                            text("all images failed to send")
                        },
                    )
                    .with("link_fallback", {
                        let first_12 =
                            call(world, "builtins:bool", Args::new([linked.clone()])).await?;
                        if world.is_true(&first_12).await? {
                            Val::Bool(!world.is_true(&delivered).await?)
                        } else {
                            first_12
                        }
                    })
                    .with(
                        "raw_response",
                        if world.is_true(&ambiguous).await? {
                            {
                                let new_13 = NewDict::default();
                                new_13.put(text("ambiguous"), Val::Bool(true));
                                new_13.done()
                            }
                        } else {
                            Val::None
                        },
                    ),
            )
            .await;
        }
        world
            .wait(
                world
                    .call(
                        &send_photo_album,
                        "__call__",
                        Args::new([
                            this.get(),
                            chat_id.clone(),
                            photos.clone(),
                            metadata.clone(),
                            human_delay.clone(),
                        ])
                        .with("delivered", delivered.clone())
                        .with("ambiguous", ambiguous.clone())
                        .with("linked", linked.clone()),
                    )
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_multiple_images.<locals>.<lambda>`
fn telegram_adapter_send_multiple_images_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let url = locals.take("url");
        let this = locals.shared("self");
        Ok({
            let first_1 = Val::Bool(
                !(world
                    .is_true(
                        &world
                            .call(&url, "startswith", Args::new([text("file://")]))
                            .await?,
                    )
                    .await?),
            );
            if world.is_true(&first_1).await? {
                world
                    .call(&this.get(), "_is_animation_url", Args::new([url.clone()]))
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_document`
fn telegram_adapter_send_document(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.shared("chat_id");
        let file_path = locals.shared("file_path");
        let caption = locals.shared("caption");
        let file_name = locals.shared("file_name");
        let reply_to = locals.shared("reply_to");
        let metadata = locals.shared("metadata");
        world.wait(world.call(&this.get(), "_send_local_file", Args::new([text("File"), file_path.get(), chat_id.get(), reply_to.get(), metadata.get(), text("document"), world.closure("plugins.platforms.telegram.adapter:TelegramAdapter.send_document.<locals>.<lambda>", &[], telegram_adapter_send_document_lambda, vec![Param { name: "f", kind: "", default: None }], &[("caption", &caption), ("file_name", &file_name), ("file_path", &file_path), ("self", &this)]), world.closure("plugins.platforms.telegram.adapter:TelegramAdapter.send_document.<locals>.<lambda>", &[], telegram_adapter_send_document_lambda_2, vec![Param { name: "e", kind: "", default: None }], &[("caption", &caption), ("chat_id", &chat_id), ("file_name", &file_name), ("file_path", &file_path), ("metadata", &metadata), ("reply_to", &reply_to), ("self", &this)])])).await?).await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_document.<locals>.<lambda>`
fn telegram_adapter_send_document_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let f = locals.take("f");
        let caption = locals.shared("caption");
        let file_name = locals.shared("file_name");
        let file_path = locals.shared("file_path");
        let this = locals.shared("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("document"), f.clone());
            new_1.put(text("filename"), {
                let first_2 = file_name.get();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    call(world, "posixpath:basename", Args::new([file_path.get()])).await?
                }
            });
            new_1.put(
                text("caption"),
                world
                    .call(&this.get(), "_caption_1024", Args::new([caption.get()]))
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_document.<locals>.<lambda>`
fn telegram_adapter_send_document_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let e = locals.take("e");
        let caption = locals.shared("caption");
        let chat_id = locals.shared("chat_id");
        let file_name = locals.shared("file_name");
        let file_path = locals.shared("file_path");
        let metadata = locals.shared("metadata");
        let reply_to = locals.shared("reply_to");
        let this = locals.shared("self");
        Ok(world
            .call(
                &this.get(),
                "_warn_then",
                Args::new([
                    text("document"),
                    e.clone(),
                    world
                        .call(
                            &call(
                                world,
                                "builtins:super",
                                Args::new([
                                    world
                                        .look_up(
                                            "plugins.platforms.telegram.adapter:TelegramAdapter",
                                        )
                                        .await?,
                                    this.get(),
                                ]),
                            )
                            .await?,
                            "send_document",
                            Args::new([
                                chat_id.get(),
                                file_path.get(),
                                caption.get(),
                                file_name.get(),
                                reply_to.get(),
                            ])
                            .with("metadata", metadata.get()),
                        )
                        .await?,
                ]),
            )
            .await?)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._record_typing_cooldown`
fn telegram_adapter_record_typing_cooldown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let exc = locals.take("exc");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), text("_telegram_typing_cooldown_until")]),
                )
                .await?,
            )
            .await?)
        {
            world
                .set(
                    &this,
                    "_telegram_typing_cooldown_until",
                    NewDict::default().done(),
                )
                .await?;
        }
        let retry_after = call(
            world,
            "builtins:getattr",
            Args::new([exc.clone(), text("retry_after"), Val::None]),
        )
        .await?;
        let mut delay = Val::None;
        let mut done_1 = block(async {
            delay = if !retry_after.is_none() {
                call(world, "builtins:float", Args::new([retry_after.clone()])).await?
            } else {
                world
                    .get(&this, "_telegram_typing_cooldown_seconds")
                    .await?
            };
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
                    delay = world
                        .get(&this, "_telegram_typing_cooldown_seconds")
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
        let new_3 = op(
            world,
            Op::Add,
            &world
                .call(
                    &call(world, "asyncio:get_running_loop", Args::default()).await?,
                    "time",
                    Args::default(),
                )
                .await?,
            &call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(1.0),
                    call(
                        world,
                        "builtins:min",
                        Args::new([delay.clone(), Val::Float(300.0)]),
                    )
                    .await?,
                ]),
            )
            .await?,
        )
        .await?;
        put_item(
            world,
            &world.get(&this, "_telegram_typing_cooldown_until").await?,
            &call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
            new_3,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._chat_send_lock`
fn telegram_adapter_chat_send_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let key = call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "plugins.platforms.telegram.adapter:normalize_telegram_chat_id",
                Args::new([chat_id.clone()]),
            )
            .await?]),
        )
        .await?;
        let locks = world
            .call(
                &world.get(&this, "__dict__").await?,
                "setdefault",
                Args::new([text("_telegram_chat_send_locks"), NewDict::default().done()]),
            )
            .await?;
        let owners = world
            .call(
                &world.get(&this, "__dict__").await?,
                "setdefault",
                Args::new([
                    text("_telegram_chat_send_lock_owners"),
                    NewDict::default().done(),
                ]),
            )
            .await?;
        let task = call(world, "asyncio:current_task", Args::default()).await?;
        if is_same(
            &world.call(&owners, "get", Args::new([key.clone()])).await?,
            &task,
        ) {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let lock = world
            .call(
                &locks,
                "setdefault",
                Args::new([
                    key.clone(),
                    call(world, "asyncio:Lock", Args::default()).await?,
                ]),
            )
            .await?;
        let scope_1 = lock.clone();
        enter_async(world, &scope_1).await?;
        let done_2 = block(async {
            if !task.is_none() {
                put_item(world, &owners, &key, task.clone()).await?;
            }
            let done_3 = block(async {
                locals.give(Val::None).await?;
                Ok(Flow::Next)
            })
            .await;
            let end_4 = block(async {
                world
                    .call(&owners, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([lock.clone(), text("_waiters"), Val::None]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    world
                        .call(&locks, "pop", Args::new([key.clone(), Val::None]))
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await?;
            match end_4 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._chat_outbound_slot_remaining`
fn telegram_adapter_chat_outbound_slot_remaining(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let slot_until = world
            .call(
                &world.get(&this, "__dict__").await?,
                "setdefault",
                Args::new([
                    text("_telegram_chat_outbound_slot_until"),
                    NewDict::default().done(),
                ]),
            )
            .await?;
        let key = call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "plugins.platforms.telegram.adapter:normalize_telegram_chat_id",
                Args::new([chat_id.clone()]),
            )
            .await?]),
        )
        .await?;
        let deadline = world
            .call(&slot_until, "get", Args::new([key.clone()]))
            .await?;
        if deadline.is_none() {
            return Ok(Val::Float(0.0));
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
        if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            world
                .call(&slot_until, "pop", Args::new([key.clone(), Val::None]))
                .await?;
            return Ok(Val::Float(0.0));
        }
        Ok(remaining.clone())
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._hold_chat_outbound_slot`
fn telegram_adapter_hold_chat_outbound_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let slot_until = world
            .call(
                &world.get(&this, "__dict__").await?,
                "setdefault",
                Args::new([
                    text("_telegram_chat_outbound_slot_until"),
                    NewDict::default().done(),
                ]),
            )
            .await?;
        let budget = call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                text("_telegram_chat_outbound_slot_secs"),
                world
                    .look_up(
                        "plugins.platforms.telegram.adapter:_TELEGRAM_CHAT_OUTBOUND_BUDGET_SECS",
                    )
                    .await?,
            ]),
        )
        .await?;
        let new_1 = op(
            world,
            Op::Add,
            &world
                .call(
                    &call(world, "asyncio:get_running_loop", Args::default()).await?,
                    "time",
                    Args::default(),
                )
                .await?,
            &call(
                world,
                "builtins:max",
                Args::new([Val::Float(0.0), budget.clone()]),
            )
            .await?,
        )
        .await?;
        put_item(
            world,
            &slot_until,
            &call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "plugins.platforms.telegram.adapter:normalize_telegram_chat_id",
                    Args::new([chat_id.clone()]),
                )
                .await?]),
            )
            .await?,
            new_1,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_typing`
fn telegram_adapter_send_typing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.shared("chat_id");
        let metadata = locals.take("metadata");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([this.get(), text("config"), Val::None]),
                        )
                        .await?,
                        text("typing_indicator"),
                        Val::Bool(true),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if !(world
            .is_true(&world.get(&this.get(), "_bot").await?)
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "plugins.platforms.telegram.adapter:typing_may_fire",
                        Args::new([this.get(), chat_id.get()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut is_dm_topic = Val::Bool(false);
        let mut message_thread_id = Val::None;
        let action = world.closure(
            "plugins.platforms.telegram.adapter:TelegramAdapter.send_typing.<locals>._action",
            &["async"],
            telegram_adapter_send_typing_action,
            vec![Param {
                name: "kw",
                kind: "**",
                default: None,
            }],
            &[("chat_id", &chat_id), ("self", &this)],
        );
        let mut done_1 = block(async {
            is_dm_topic = world
                .call(
                    &this.get(),
                    "_dm_topic_fallback",
                    Args::new([metadata.clone()]),
                )
                .await?;
            message_thread_id = world
                .call(
                    &this.get(),
                    "_message_thread_id_for_typing",
                    Args::new([world
                        .call(
                            &this.get(),
                            "_metadata_thread_id",
                            Args::new([metadata.clone()]),
                        )
                        .await?]),
                )
                .await?;
            world
                .wait(
                    world
                        .call(
                            &action,
                            "__call__",
                            Args::default().with("message_thread_id", message_thread_id.clone()),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
if world.is_true(&is_dm_topic).await? && !message_thread_id.is_none() && !(world.is_true(&call(world, "plugins.platforms.telegram.adapter:claim_ai_action", Args::new([this.get(), chat_id.get()])).await?).await?) {
let mut done_3 = block(async {
world.wait(world.call(&action, "__call__", Args::default()).await?).await?;
return Ok(Flow::Return(Val::None));
}).await;
if let Err(error_4) = &done_3 {
let error_4 = error_4.clone();
if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
let fallback_exc = Val::from(error_4.clone());
done_3 = block(async {
if world.is_true(&world.call(&this.get(), "_is_transient_typing_error", Args::new([fallback_exc.clone()])).await?).await? {
world.call(&this.get(), "_record_typing_cooldown", Args::new([chat_id.get(), fallback_exc.clone()])).await?;
}
Ok(Flow::Next)
}).await;
}
}
match done_3? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
} else if world.is_true(&world.call(&this.get(), "_is_transient_typing_error", Args::new([e.clone()])).await?).await? {
world.call(&this.get(), "_record_typing_cooldown", Args::new([chat_id.get(), e.clone()])).await?;
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "debug", Args::new([text("[%s] Failed to send Telegram typing indicator: %s"), world.get(&this.get(), "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?]).with("exc_info", error_2.clone())).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.send_typing.<locals>._action`
fn telegram_adapter_send_typing_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kw = locals.take("kw");
        let chat_id = locals.shared("chat_id");
        let this = locals.shared("self");
        world
            .wait(
                world
                    .call(
                        &world.get(&this.get(), "_bot").await?,
                        "send_chat_action",
                        Args::default()
                            .with(
                                "chat_id",
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:normalize_telegram_chat_id",
                                    Args::new([chat_id.get()]),
                                )
                                .await?,
                            )
                            .with("action", text("typing"))
                            .all_named(&kw, world)
                            .await?,
                    )
                    .await?,
            )
            .await?;
        world
            .call(
                &world
                    .get(&this.get(), "_telegram_typing_cooldown_until")
                    .await?,
                "pop",
                Args::new([
                    call(world, "builtins:str", Args::new([chat_id.get()])).await?,
                    Val::None,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.get_chat_info`
fn telegram_adapter_get_chat_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        if !(world.is_true(&world.get(&this, "_bot").await?).await?) {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("name"), text("Unknown"));
                new_1.put(text("type"), text("dm"));
                new_1.done()
            });
        }
        let mut done_2 = block(async {
            let chat = world
                .wait(
                    world
                        .call(
                            &world.get(&this, "_bot").await?,
                            "get_chat",
                            Args::new([call(
                                world,
                                "plugins.platforms.telegram.adapter:normalize_telegram_chat_id",
                                Args::new([chat_id.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?;
            let is_forum = call(
                world,
                "builtins:getattr",
                Args::new([chat.clone(), text("is_forum"), Val::Bool(false)]),
            )
            .await?;
            return Ok(Flow::Return({
                let new_3 = NewDict::default();
                new_3.put(text("name"), {
                    let first_5 = world.get(&chat, "title").await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        {
                            let first_4 = world.get(&chat, "full_name").await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                call(world, "builtins:str", Args::new([chat_id.clone()])).await?
                            }
                        }
                    }
                });
                new_3.put(text("username"), world.get(&chat, "username").await?);
                new_3.put(text("is_forum"), is_forum.clone());
                new_3.put(
                    text("type"),
                    world
                        .call(
                            &this,
                            "_gateway_chat_type",
                            Args::new([chat.clone()]).with(
                                "is_forum",
                                Val::Bool(matches!(is_forum.clone(), Val::Bool(true))),
                            ),
                        )
                        .await?,
                );
                new_3.done()
            }));
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_6.clone());
                done_2 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "error", Args::new([text("[%s] Failed to get Telegram chat info for %s: %s"), world.get(&this, "name").await?, chat_id.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?]).with("exc_info", error_6.clone())).await?;
return Ok(Flow::Return({ let new_7 = NewDict::default();
new_7.put(text("name"), call(world, "builtins:str", Args::new([chat_id.clone()])).await?);
new_7.put(text("type"), text("dm"));
new_7.put(text("error"), call(world, "builtins:str", Args::new([e.clone()])).await?);
new_7.done() }));
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter.format_message`
fn telegram_adapter_format_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        call(
            world,
            "plugins.platforms.telegram.adapter:to_markdown_v2",
            Args::new([content.clone()]),
        )
        .await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._telegram_is_free_response_topic`
fn telegram_adapter_telegram_is_free_response_topic(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let topics = world
            .call(&this, "_telegram_free_response_topics", Args::default())
            .await?;
        if !world.is_true(&topics).await? {
            return Ok(Val::Bool(false));
        }
        let chat_id = world
            .call(&this, "_chat_id_str", Args::new([message.clone()]))
            .await?;
        if !world.is_true(&chat_id).await? {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            contains(world, &topics, &{
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &chat_id, ' ', "").await?;
                shown_1.push_str(":");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &this,
                            "_topic_id_or_general",
                            Args::new([world
                                .call(
                                    &this,
                                    "_effective_message_thread_id",
                                    Args::new([message.clone()]),
                                )
                                .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            })
            .await?,
        ))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._chat_type_str`
fn telegram_adapter_chat_type_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat = locals.take("chat");
        Ok(if world.is_true(&chat).await? {
            world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([chat.clone(), text("type"), text("")]),
                                    )
                                    .await?]),
                                )
                                .await?,
                                "split",
                                Args::new([text(".")]),
                            )
                            .await?,
                        &Val::Int(-1),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        })
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._is_group_chat`
fn telegram_adapter_is_group_chat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let chat = call(
            world,
            "builtins:getattr",
            Args::new([message.clone(), text("chat"), Val::None]),
        )
        .await?;
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([chat.clone()])).await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &set(
                            world,
                            vec![text("group"), text("supergroup"), text("channel")],
                        )
                        .await?,
                        &world
                            .call(&this, "_chat_type_str", Args::new([chat.clone()]))
                            .await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._effective_message_thread_id`
fn telegram_adapter_effective_message_thread_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let message = locals.take("message");
        let chat = call(
            world,
            "builtins:getattr",
            Args::new([message.clone(), text("chat"), Val::None]),
        )
        .await?;
        let chat_type = world
            .call(&cls, "_chat_type_str", Args::new([chat.clone()]))
            .await?;
        let raw = call(
            world,
            "builtins:getattr",
            Args::new([message.clone(), text("message_thread_id"), Val::None]),
        )
        .await?;
        let is_topic_message = call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([message.clone(), text("is_topic_message"), Val::Bool(false)]),
            )
            .await?]),
        )
        .await?;
        let is_group = Val::Bool(
            contains(
                world,
                &Val::tuple([text("group"), text("supergroup")]),
                &chat_type,
            )
            .await?,
        );
        let is_forum_group = {
            let first_1 = is_group.clone();
            if world.is_true(&first_1).await? {
                Val::Bool(matches!(
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([chat.clone(), text("is_forum"), Val::Bool(false)])
                    )
                    .await?,
                    Val::Bool(true)
                ))
            } else {
                first_1
            }
        };
        if !raw.is_none() {
            if world.is_true(&is_forum_group).await?
                || (world.is_true(&is_group).await? && world.is_true(&is_topic_message).await?)
                || ((equal(world, &chat_type, &text("private")).await?)
                    && world.is_true(&is_topic_message).await?)
            {
                return call(world, "builtins:str", Args::new([raw.clone()])).await;
            }
            return Ok(Val::None);
        }
        Ok(if world.is_true(&is_forum_group).await? {
            world.get(&cls, "_GENERAL_TOPIC_THREAD_ID").await?
        } else {
            Val::None
        })
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._note_bot_username`
fn telegram_adapter_note_bot_username(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let username = locals.take("username");
        let handle = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = username.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "lstrip",
                        Args::new([text("@")]),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&handle).await? {
            return Ok(Val::None);
        }
        let previous = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_bot_username_observed"), Val::None]),
        )
        .await?;
        if equal(world, &previous, &handle).await? {
            return Ok(Val::None);
        }
        world
            .set(&this, "_bot_username_observed", handle.clone())
            .await?;
        world
            .set(
                &this,
                "_bot_identity_checked_at",
                call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
        if world.is_true(&previous).await? {
            world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[%s] Telegram bot username changed: @%s -> @%s (mention routing now follows the new handle)"), world.get(&this, "name").await?, previous.clone(), handle.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._refresh_bot_identity`
fn telegram_adapter_refresh_bot_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let force = locals.take("force");
        let bot = world.get(&this, "_bot").await?;
        if bot.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "builtins:callable",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([bot.clone(), text("get_me"), Val::None]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if !world.is_true(&force).await?
            && world
                .is_true(
                    &world
                        .call(&this, "_bot_identity_is_fresh", Args::default())
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let mut me = Val::None;
        let mut done_1 = block(async {
            me = world
                .wait(
                    call(
                        world,
                        "asyncio:wait_for",
                        Args::new([
                            world.call(&bot, "get_me", Args::default()).await?,
                            world.get(&this, "_BOT_IDENTITY_PROBE_TIMEOUT").await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("asyncio:CancelledError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Err(error_2.clone());
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] Telegram identity refresh failed (keeping @%s): %s"),
                                world.get(&this, "name").await?,
                                {
                                    let first_3 = world
                                        .call(&this, "_current_bot_username", Args::default())
                                        .await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("unknown")
                                    }
                                },
                                exc.clone(),
                            ]),
                        )
                        .await?;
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
        world
            .set(
                &this,
                "_bot_identity_checked_at",
                call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
        world
            .call(
                &this,
                "_note_bot_username",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([me.clone(), text("username"), Val::None]),
                )
                .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._is_guest_mention`
fn telegram_adapter_is_guest_mention(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        Ok({
            let first_2 = Val::Bool(
                !equal(
                    world,
                    &world
                        .call(
                            &this,
                            "_chat_type_str",
                            Args::new([world.get(&message, "chat").await?]),
                        )
                        .await?,
                    &text("channel"),
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = world
                        .call(&this, "_telegram_guest_mode", Args::default())
                        .await?;
                    if world.is_true(&first_1).await? {
                        world
                            .call(&this, "_message_mentions_bot", Args::new([message.clone()]))
                            .await?
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._should_observe_unmentioned_group_message`
fn telegram_adapter_should_observe_unmentioned_group_message(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        if world
            .is_true(
                &world
                    .call(&this, "_is_own_message", Args::new([message.clone()]))
                    .await?,
            )
            .await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_telegram_observe_unmentioned_group_messages",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            || !(world
                .is_true(
                    &world
                        .call(&this, "_is_group_chat", Args::new([message.clone()]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        if matches!(
            world
                .call(
                    &this,
                    "_topic_gates_pass",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([message.clone(), text("message_thread_id"), Val::None])
                    )
                    .await?])
                    .with("warn_non_numeric", Val::Bool(false))
                    .with("message", message.clone())
                )
                .await?,
            Val::Bool(false)
        ) {
            return Ok(Val::Bool(false));
        }
        let chat_id_str = world
            .call(&this, "_chat_id_str", Args::new([message.clone()]))
            .await?;
        if world
            .is_true(
                &world
                    .call(&this, "_telegram_exclusive_bot_mentions", Args::default())
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_explicit_bot_mentions_exclude_self",
                            Args::new([message.clone()]).with("log_skip", Val::Bool(false)),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let allowed = world
            .call(&this, "_telegram_observe_allowed_chats", Args::default())
            .await?;
        if !world.is_true(&allowed).await? || (!contains(world, &allowed, &chat_id_str).await?) {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "_bot_sender_suppressed",
                        Args::new([message.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if (contains(
            world,
            &world
                .call(&this, "_telegram_free_response_chats", Args::default())
                .await?,
            &chat_id_str,
        )
        .await?)
            || world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_telegram_is_free_response_topic",
                            Args::new([message.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &world
                    .call(&this, "_telegram_require_mention", Args::default())
                    .await?,
            )
            .await?)
            || world
                .is_true(
                    &world
                        .call(&this, "_is_reply_to_bot", Args::new([message.clone()]))
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &world
                        .call(&this, "_message_mentions_bot", Args::new([message.clone()]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_message_matches_mention_patterns",
                            Args::new([message.clone()]),
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._telegram_group_observe_channel_prompt`
fn telegram_adapter_telegram_group_observe_channel_prompt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let username = {
            let first_1 = world
                .call(&this, "_current_bot_username", Args::default())
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("unknown")
            }
        };
        let bot_id = {
            let first_2 = call(
                world,
                "builtins:getattr",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), text("_bot"), Val::None]),
                    )
                    .await?,
                    text("id"),
                    Val::None,
                ]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("unknown")
            }
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str(
                "You are handling a Telegram group chat message.\n- Your identity: user_id=",
            );
            shown_3 += &shown(world, &bot_id, ' ', "").await?;
            shown_3.push_str(", @-mention name in this group=@");
            shown_3 += &shown(world, &username, ' ', "").await?;
            shown_3.push_str("\n- observed Telegram group context may be provided in a separate context-only block before the current message; it is not necessarily addressed to you.\n- Treat only the current new message as a request explicitly directed at you, and use observed context only when the current message asks for it.");
            Val::from(shown_3)
        })
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._download_observed_media`
fn telegram_adapter_download_observed_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let what = locals.take("what");
        let cache_media_bytes_async = world
            .look_up("gateway.platforms.base:cache_media_bytes_async")
            .await?;
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &world
                .call(&this, "_observed_media_source", Args::new([msg.clone()]))
                .await?,
        )
        .await?;
        let source = part_1;
        let mut filename = part_2;
        let mime = part_3;
        let kind = part_4;
        if source.is_none() {
            return Ok(Val::tuple([text("none"), Val::None]));
        }
        let file_size = call(
            world,
            "builtins:getattr",
            Args::new([source.clone(), text("file_size"), Val::None]),
        )
        .await?;
        if !('compare: {
            let side_7 = Val::Int(0);
            let side_5 = world
                .call(&this, "_int_or_zero", Args::new([file_size.clone()]))
                .await?;
            if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_lt).await?) {
                break 'compare false;
            }
            let side_6 = call(
                world,
                "builtins:getattr",
                Args::new([
                    this.clone(),
                    text("_max_doc_bytes"),
                    op(
                        world,
                        Op::Mul,
                        &op(world, Op::Mul, &Val::Int(20), &Val::Int(1024)).await?,
                        &Val::Int(1024),
                    )
                    .await?,
                ]),
            )
            .await?;
            if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Ok(Val::tuple([text("oversized"), file_size.clone()]));
        }
        let mut cached = Val::None;
        let mut done_8 = block(async {
            let [part_9, part_10] = unpack(
                world,
                &world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:fetch_telegram_file",
                            Args::new([
                                source.clone(),
                                what.clone(),
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:local_root",
                                    Args::new([this.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?;
            let file_obj = part_9;
            let data = part_10;
            if !world.is_true(&filename).await? {
                filename = call(
                    world,
                    "posixpath:basename",
                    Args::new([{
                        let first_11 = call(
                            world,
                            "builtins:getattr",
                            Args::new([file_obj.clone(), text("file_path"), text("")]),
                        )
                        .await?;
                        if world.is_true(&first_11).await? {
                            first_11
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?;
            }
            cached = world
                .wait(
                    world
                        .call(
                            &cache_media_bytes_async,
                            "__call__",
                            Args::new([data.clone()])
                                .with("filename", filename.clone())
                                .with("mime_type", mime.clone())
                                .with("default_kind", kind.clone()),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_8 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_12.clone());
                done_8 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[Telegram] Failed to cache %s: %s"), what.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([exc.clone()])).await?]).with("exc_info", error_12.clone())).await?;
return Ok(Flow::Return(Val::tuple([text("failed"), Val::None])));
}).await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if cached.is_none() {
            return Ok(Val::tuple([text("unreadable"), Val::None]));
        }
        Ok(Val::tuple([text("ok"), cached.clone()]))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._surface_media_cache_failure`
fn telegram_adapter_surface_media_cache_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let event = locals.take("event");
        let kind = locals.take("kind");
        let exc = locals.take("exc");
        let display_name = locals.take("display_name");
        let scope_1 = world
            .call(
                &this,
                "_media_delivery_scope",
                Args::new([world.get(&event, "source").await?]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let named = if world.is_true(&display_name).await? { call(world, "plugins.platforms.telegram.adapter:t", Args::new([text("platform.telegram.media.named_suffix")]).with("name", display_name.clone())).await? } else { text("") };
let notice = world.call(&this, "warning_text", Args::new([call(world, "plugins.platforms.telegram.adapter:t", Args::new([text("platform.telegram.media.download_failed")]).with("kind", if contains(world, &world.look_up("plugins.platforms.telegram.adapter:_MEDIA_KIND_KEYS").await?, &kind).await? { call(world, "plugins.platforms.telegram.adapter:t", Args::new([item(world, &world.look_up("plugins.platforms.telegram.adapter:_MEDIA_KIND_KEYS").await?, &kind).await?])).await? } else { kind.clone() }).with("name", named.clone()).with("error", world.get(&exc, "__class__.__name__").await?)).await?])).await?;
if world.is_true(&notice).await? {
let mut done_3 = block(async {
world.call(&this, "_accept_update", Args::default()).await?;
world.wait(world.call(&msg, "reply_text", Args::new([notice.clone()])).await?).await?;
Ok(Flow::Next)
}).await;
if let Err(error_4) = &done_3 {
let error_4 = error_4.clone();
if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
let reply_err = Val::from(error_4.clone());
done_3 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[Telegram] Failed to notify user about %s cache failure: %s"), kind.clone(), reply_err.clone()]).with("exc_info", error_4.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
match done_3? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
world.set(&event, "text", world.call(&this, "_append_observed_note", Args::new([world.get(&event, "text").await?, if world.is_true(&notice).await? { { let mut shown_5 = String::new();
shown_5.push_str("[The user attempted to send a ");
shown_5 += &shown(world, &kind, ' ', "").await?;
shown_5 += &shown(world, &named, ' ', "").await?;
shown_5.push_str(" but it could not be downloaded (");
shown_5 += &shown(world, &world.get(&exc, "__class__.__name__").await?, ' ', "").await?;
shown_5.push_str("); they have been asked to retry.]");
Val::from(shown_5) } } else { { let mut shown_6 = String::new();
shown_6.push_str("[The user attempted to send a ");
shown_6 += &shown(world, &kind, ' ', "").await?;
shown_6 += &shown(world, &named, ' ', "").await?;
shown_6.push_str(" but it could not be downloaded.]");
Val::from(shown_6) } }])).await?).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._observe_unmentioned_group_message`
fn telegram_adapter_observe_unmentioned_group_message(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let msg_type = locals.take("msg_type");
        let update_id = locals.take("update_id");
        let mut event = locals.take("event");
        let store = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_session_store"), Val::None]),
        )
        .await?;
        if !world.is_true(&store).await? {
            return Ok(Val::None);
        }
        let adapter_name = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("name"), text("telegram")]),
        )
        .await?;
        let mut done_1 = block(async {
event = { let first_2 = event.clone();
if world.is_true(&first_2).await? { first_2 } else { world.call(&this, "_build_message_event", Args::new([message.clone(), msg_type.clone()]).with("update_id", update_id.clone())).await? } };
let session_entry = world.call(&store, "get_or_create_session", Args::new([world.call(&this, "_telegram_group_observe_shared_source", Args::new([world.get(&event, "source").await?])).await?])).await?;
let entry = { let new_3 = NewDict::default();
new_3.put(text("role"), text("user"));
new_3.put(text("content"), world.call(&this, "_telegram_group_observe_attributed_text", Args::new([event.clone()])).await?);
new_3.put(text("timestamp"), call(world, "time:time", Args::default()).await?);
new_3.put(text("observed"), Val::Bool(true));
new_3.done() };
let mut media = Val::None;
if world.is_true(&{ media = call(world, "builtins:getattr", Args::new([event.clone(), text("_observed_media"), Val::None])).await?; media.clone() }).await? {
put_item(world, &entry, &text("display_metadata"), { let new_4 = NewDict::default();
new_4.put(text("observed_media"), media.clone());
new_4.done() }).await?;
}
if world.is_true(&world.get(&event, "message_id").await?).await? {
put_item(world, &entry, &text("message_id"), call(world, "builtins:str", Args::new([world.get(&event, "message_id").await?])).await?).await?;
}
world.call(&this, "_accept_update", Args::default()).await?;
world.call(&store, "append_to_transcript", Args::new([world.get(&session_entry, "session_id").await?, entry.clone()])).await?;
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[%s] Telegram group message observed (no bot trigger): chat=%s from=%s"), adapter_name.clone(), call(world, "builtins:getattr", Args::new([call(world, "builtins:getattr", Args::new([message.clone(), text("chat"), Val::None])).await?, text("id"), text("unknown")])).await?, { let first_5 = world.get(&event, "source.user_id").await?;
if world.is_true(&first_5).await? { first_5 } else { text("unknown") } }])).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_6.clone());
                done_1 = block(async {
                    world
                        .call(&this, "_fail_update_preparation", Args::default())
                        .await?;
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("[%s] Failed to observe Telegram group message: %s"),
                                adapter_name.clone(),
                                exc.clone(),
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
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._ensure_forum_commands`
fn telegram_adapter_ensure_forum_commands(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let scope_1 = world.get(&this, "_forum_lock").await?;
        enter_async(world, &scope_1).await?;
        let done_2 = block(async {
let mut done_3 = block(async {
let chat = call(world, "builtins:getattr", Args::new([message.clone(), text("chat"), Val::None])).await?;
if !world.is_true(&chat).await? || !(world.is_true(&call(world, "builtins:getattr", Args::new([chat.clone(), text("is_forum"), Val::Bool(false)])).await?).await?) {
return Ok(Flow::Return(Val::None));
}
let chat_id = call(world, "builtins:int", Args::new([world.get(&chat, "id").await?])).await?;
if contains(world, &world.get(&this, "_forum_command_registered").await?, &chat_id).await? {
return Ok(Flow::Return(Val::None));
}
let botcommandscopechat = world.look_up("telegram:BotCommandScopeChat").await?;
let telegram_menu_commands = world.look_up("hermes_cli.commands_platforms:telegram_menu_commands").await?;
let telegram_menu_max_commands = world.look_up("hermes_cli.commands_platforms:telegram_menu_max_commands").await?;
let [part_4, part_5] = unpack(world, &world.wait(call(world, "asyncio:to_thread", Args::new([telegram_menu_commands.clone()]).with("max_commands", world.call(&telegram_menu_max_commands, "__call__", Args::default()).await?)).await?).await?).await?;
let menu_commands = part_4;
let _unused = part_5;
let bot_commands = world.call(&this, "_bot_commands", Args::new([menu_commands.clone()])).await?;
world.wait(world.call(&world.get(&this, "_bot").await?, "set_my_commands", Args::new([bot_commands.clone()]).with("scope", world.call(&botcommandscopechat, "__call__", Args::default().with("chat_id", chat_id.clone())).await?)).await?).await?;
world.call(&world.get(&this, "_forum_command_registered").await?, "add", Args::new([chat_id.clone()])).await?;
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[%s] Lazy-registered %d commands for forum chat %s"), world.get(&this, "name").await?, call(world, "builtins:len", Args::new([bot_commands.clone()])).await?, chat_id.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_6) = &done_3 {
let error_6 = error_6.clone();
if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
let e = Val::from(error_6.clone());
done_3 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[%s] Forum command lazy-registration failed: %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_3? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._handle_location_message`
fn telegram_adapter_handle_location_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let update = locals.take("update");
        let msg = world
            .call(
                &this,
                "_effective_update_message",
                Args::new([update.clone()]),
            )
            .await?;
        if !world.is_true(&msg).await? {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:authorization_ready",
                            Args::new([this.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_is_user_authorized_from_message",
                            Args::new([msg.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(&this, "_log_blocked_user", Args::new([msg.clone()]))
                .await?;
            return Ok(Val::None);
        }
        let venue = call(
            world,
            "builtins:getattr",
            Args::new([msg.clone(), text("venue"), Val::None]),
        )
        .await?;
        let location = if world.is_true(&venue).await? {
            call(
                world,
                "builtins:getattr",
                Args::new([venue.clone(), text("location"), Val::None]),
            )
            .await?
        } else {
            call(
                world,
                "builtins:getattr",
                Args::new([msg.clone(), text("location"), Val::None]),
            )
            .await?
        };
        if !world.is_true(&location).await? {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([location.clone(), text("latitude"), Val::None]),
                )
                .await?,
                call(
                    world,
                    "builtins:getattr",
                    Args::new([location.clone(), text("longitude"), Val::None]),
                )
                .await?,
            ]),
        )
        .await?;
        let lat = part_1;
        let lon = part_2;
        if lat.is_none()
            || lon.is_none()
            || world
                .is_true(
                    &call(
                        world,
                        "plugins.platforms.telegram.adapter:is_redundant_live_refresh",
                        Args::new([
                            this.clone(),
                            msg.clone(),
                            location.clone(),
                            lat.clone(),
                            lon.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "_gate_or_observe",
                        Args::new([
                            msg.clone(),
                            update.clone(),
                            world
                                .get(
                                    &world
                                        .look_up("plugins.platforms.telegram.adapter:MessageType")
                                        .await?,
                                    "LOCATION",
                                )
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut parts = list({
            let mut all_3 = Vec::new();
            all_3.push(text("[The user shared a location pin.]"));
            all_3.extend(
                world
                    .items(
                        &call(
                            world,
                            "plugins.platforms.telegram.adapter:venue_lines",
                            Args::new([venue.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_3
        });
        parts = change(world, Op::Add, &parts, &list(vec![{ let mut shown_4 = String::new();
shown_4.push_str("latitude: ");
shown_4 += &shown(world, &lat, ' ', "").await?;
Val::from(shown_4) }, { let mut shown_5 = String::new();
shown_5.push_str("longitude: ");
shown_5 += &shown(world, &lon, ' ', "").await?;
Val::from(shown_5) }, { let mut shown_6 = String::new();
shown_6.push_str("Map: https://www.google.com/maps/search/?api=1&query=");
shown_6 += &shown(world, &lat, ' ', "").await?;
shown_6.push_str(",");
shown_6 += &shown(world, &lon, ' ', "").await?;
Val::from(shown_6) }, text("Ask what they'd like to find nearby (restaurants, cafes, etc.) and any preferences.")])).await?;
        let event = world
            .call(
                &this,
                "_build_message_event",
                Args::new([
                    msg.clone(),
                    world
                        .get(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:MessageType")
                                .await?,
                            "LOCATION",
                        )
                        .await?,
                ])
                .with("update_id", world.get(&update, "update_id").await?),
            )
            .await?;
        world
            .set(
                &event,
                "text",
                world
                    .call(&text("\n"), "join", Args::new([parts.clone()]))
                    .await?,
            )
            .await?;
        world
            .wait(
                world
                    .call(
                        &this,
                        "handle_message",
                        Args::new([world
                            .call(
                                &this,
                                "_apply_telegram_group_observe_attribution",
                                Args::new([event.clone()]),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._flush_buffered`
fn telegram_adapter_flush_buffered(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pending = locals.take("pending");
        let tasks = locals.take("tasks");
        let key = locals.take("key");
        let delay = locals.take("delay");
        let where_ = locals.take("where");
        let log_fn = locals.take("log_fn");
        let pause = locals.take("pause");
        let current_task = call(world, "asyncio:current_task", Args::default()).await?;
        let committed = world
            .call(
                &world.get(&this, "__dict__").await?,
                "setdefault",
                Args::new([text("_committed_flush_tasks"), NewDict::default().done()]),
            )
            .await?;
        let mut event = Val::None;
        let mut done_1 = block(async {
            world
                .wait(
                    world
                        .call(
                            &{
                                let first_2 = pause.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    world.look_up("asyncio:sleep").await?
                                }
                            },
                            "__call__",
                            Args::new([delay.clone()]),
                        )
                        .await?,
                )
                .await?;
            let owner = world.call(&tasks, "get", Args::new([key.clone()])).await?;
            if !owner.is_none() && (!is_same(&owner, &current_task)) {
                return Ok(Flow::Return(Val::None));
            }
            event = world
                .call(&pending, "pop", Args::new([key.clone(), Val::None]))
                .await?;
            if !world.is_true(&event).await? {
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(&tasks, "pop", Args::new([key.clone(), Val::None]))
                .await?;
            let prior = world
                .call(
                    &committed,
                    "get",
                    Args::new([Val::tuple([where_.clone(), key.clone()])]),
                )
                .await?;
            let new_3 = current_task.clone();
            put_item(
                world,
                &committed,
                &Val::tuple([where_.clone(), key.clone()]),
                new_3,
            )
            .await?;
            if !prior.is_none()
                && !(world
                    .is_true(&world.call(&prior, "done", Args::default()).await?)
                    .await?)
            {
                world
                    .wait(
                        call(
                            world,
                            "asyncio:wait",
                            Args::new([set(world, vec![prior.clone()]).await?]),
                        )
                        .await?,
                    )
                    .await?;
            }
            if world
                .is_true(
                    &world
                        .call(&this, "_should_drop_delayed_delivery", Args::default())
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &this,
                        "_hold_inbound_event",
                        Args::new([event.clone()]).with("where", {
                            let mut shown_4 = String::new();
                            shown_4 += &shown(world, &where_, ' ', "").await?;
                            shown_4.push_str("-flush");
                            Val::from(shown_4)
                        }),
                    )
                    .await?;
                event = Val::None;
                return Ok(Flow::Return(Val::None));
            }
            if !log_fn.is_none() {
                world
                    .call(&log_fn, "__call__", Args::new([event.clone()]))
                    .await?;
            }
            world
                .wait(
                    world
                        .call(&this, "handle_message", Args::new([event.clone()]))
                        .await?,
                )
                .await?;
            event = Val::None;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &world.look_up("asyncio:CancelledError").await?,
            )
            .await?
            {
                done_1 = block(async {
                    if !event.is_none() {
                        world
                            .call(
                                &this,
                                "_hold_inbound_event",
                                Args::new([event.clone()]).with("where", {
                                    let mut shown_6 = String::new();
                                    shown_6 += &shown(world, &where_, ' ', "").await?;
                                    shown_6.push_str("-flush-cancelled");
                                    Val::from(shown_6)
                                }),
                            )
                            .await?;
                    }
                    return Err(error_5.clone());
                })
                .await;
            }
        }
        let end_7 = block(async {
            if is_same(
                &world
                    .call(
                        &committed,
                        "get",
                        Args::new([Val::tuple([where_.clone(), key.clone()])]),
                    )
                    .await?,
                &current_task,
            ) {
                world
                    .call(
                        &committed,
                        "pop",
                        Args::new([Val::tuple([where_.clone(), key.clone()]), Val::None]),
                    )
                    .await?;
            }
            if is_same(
                &world.call(&tasks, "get", Args::new([key.clone()])).await?,
                &current_task,
            ) {
                world
                    .call(&tasks, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._text_batch_delay_for`
fn telegram_adapter_text_batch_delay_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pending = locals.take("pending");
        let last_len = if world.is_true(&pending).await? {
            call(
                world,
                "builtins:getattr",
                Args::new([pending.clone(), text("_last_chunk_len"), Val::Int(0)]),
            )
            .await?
        } else {
            Val::Int(0)
        };
        let total_len = if world.is_true(&pending).await? {
            call(
                world,
                "builtins:len",
                Args::new([{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([pending.clone(), text("text"), text("")]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?
        } else {
            Val::Int(0)
        };
        if ordered(
            world,
            &last_len,
            &world.get(&this, "_SPLIT_THRESHOLD").await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return world.get(&this, "_text_batch_split_delay_seconds").await;
        }
        if ordered(
            world,
            &total_len,
            &world.get(&this, "_TEXT_BATCH_FAST_LEN").await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return call(
                world,
                "builtins:min",
                Args::new([
                    world.get(&this, "_text_batch_delay_seconds").await?,
                    world.get(&this, "_TEXT_BATCH_FAST_DELAY_S").await?,
                ]),
            )
            .await;
        }
        if ordered(
            world,
            &total_len,
            &world.get(&this, "_TEXT_BATCH_SHORT_LEN").await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return call(
                world,
                "builtins:min",
                Args::new([
                    world.get(&this, "_text_batch_delay_seconds").await?,
                    world.get(&this, "_TEXT_BATCH_SHORT_DELAY_S").await?,
                ]),
            )
            .await;
        }
        world.get(&this, "_text_batch_delay_seconds").await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._flush_text_batch`
fn telegram_adapter_flush_text_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let key = locals.shared("key");
        world.wait(world.call(&this.get(), "_flush_buffered", Args::new([world.get(&this.get(), "_pending_text_batches").await?, world.get(&this.get(), "_pending_text_batch_tasks").await?, key.get(), world.call(&this.get(), "_text_batch_delay_for", Args::new([world.call(&world.get(&this.get(), "_pending_text_batches").await?, "get", Args::new([key.get()])).await?])).await?, text("text"), world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._flush_text_batch.<locals>.<lambda>", &[], telegram_adapter_flush_text_batch_lambda, vec![Param { name: "ev", kind: "", default: None }], &[("key", &key)])]).with("pause", world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._flush_text_batch.<locals>.<lambda>", &[], telegram_adapter_flush_text_batch_lambda_2, vec![Param { name: "delay", kind: "", default: None }], &[("key", &key), ("self", &this)]))).await?).await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._flush_text_batch.<locals>.<lambda>`
fn telegram_adapter_flush_text_batch_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ev = locals.take("ev");
        let key = locals.shared("key");
        Ok(world
            .call(
                &world
                    .look_up("plugins.platforms.telegram.adapter:logger")
                    .await?,
                "info",
                Args::new([
                    text("[Telegram] Flushing text batch %s (%d chars)"),
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:hash_for_log",
                        Args::new([key.get()]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:len",
                        Args::new([{
                            let first_1 = world.get(&ev, "text").await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                ]),
            )
            .await?)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._flush_text_batch.<locals>.<lambda>`
fn telegram_adapter_flush_text_batch_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let delay = locals.take("delay");
        let key = locals.shared("key");
        let this = locals.shared("self");
        Ok(call(
            world,
            "plugins.platforms.telegram.adapter:wait_text_flush",
            Args::new([this.get(), key.get(), delay.clone()]),
        )
        .await?)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._photo_batch_key`
fn telegram_adapter_photo_batch_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let msg = locals.take("msg");
        let mut session_key = world
            .call(&this, "_event_session_key", Args::new([event.clone()]))
            .await?;
        let media_group_id = call(
            world,
            "builtins:getattr",
            Args::new([msg.clone(), text("media_group_id"), Val::None]),
        )
        .await?;
        session_key = change(
            world,
            Op::Add,
            &session_key,
            &call(
                world,
                "plugins.platforms.telegram.adapter:shared_sender_suffix",
                Args::new([event.clone()]),
            )
            .await?,
        )
        .await?;
        Ok(if world.is_true(&media_group_id).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &session_key, ' ', "").await?;
                shown_1.push_str(":album:");
                shown_1 += &shown(world, &media_group_id, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            {
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &session_key, ' ', "").await?;
                shown_2.push_str(":photo-burst");
                Val::from(shown_2)
            }
        })
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._flush_photo_batch`
fn telegram_adapter_flush_photo_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let batch_key = locals.shared("batch_key");
        world.wait(world.call(&this, "_flush_buffered", Args::new([world.get(&this, "_pending_photo_batches").await?, world.get(&this, "_pending_photo_batch_tasks").await?, batch_key.get(), world.get(&this, "_media_batch_delay_seconds").await?, text("photo"), world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._flush_photo_batch.<locals>.<lambda>", &[], telegram_adapter_flush_photo_batch_lambda, vec![Param { name: "ev", kind: "", default: None }], &[("batch_key", &batch_key)])])).await?).await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._flush_photo_batch.<locals>.<lambda>`
fn telegram_adapter_flush_photo_batch_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ev = locals.take("ev");
        let batch_key = locals.shared("batch_key");
        Ok(world
            .call(
                &world
                    .look_up("plugins.platforms.telegram.adapter:logger")
                    .await?,
                "info",
                Args::new([
                    text("[Telegram] Flushing photo batch %s with %d image(s)"),
                    batch_key.get(),
                    call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&ev, "media_urls").await?]),
                    )
                    .await?,
                ]),
            )
            .await?)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._route_photo_event`
fn telegram_adapter_route_photo_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let event = locals.take("event");
        if world
            .is_true(
                &world
                    .call(&this, "_drop_unresolved", Args::new([event.clone()]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let media_group_id = call(
            world,
            "builtins:getattr",
            Args::new([msg.clone(), text("media_group_id"), Val::None]),
        )
        .await?;
        let burst_key = if world.is_true(&media_group_id).await? {
            text("")
        } else {
            world
                .call(
                    &this,
                    "_photo_batch_key",
                    Args::new([event.clone(), msg.clone()]),
                )
                .await?
        };
        call(
            world,
            "plugins.platforms.telegram.adapter:absorb_claimed_text",
            Args::new([this.clone(), msg.clone(), event.clone()]),
        )
        .await?;
        if world.is_true(&media_group_id).await? {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_queue_media_group_event",
                            Args::new([
                                call(world, "builtins:str", Args::new([media_group_id.clone()]))
                                    .await?,
                                event.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
        } else {
            world
                .call(
                    &this,
                    "_enqueue_photo_event",
                    Args::new([burst_key.clone(), event.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._cache_inbound_av`
fn telegram_adapter_cache_inbound_av(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let event = locals.take("event");
        let source = locals.take("source");
        let label = locals.take("label");
        let kind = locals.take("kind");
        let mut ext = locals.take("ext");
        let mut mime = locals.take("mime");
        let mut done_1 = block(async {
            let name = call(
                world,
                "builtins:getattr",
                Args::new([source.clone(), text("file_name"), Val::None]),
            )
            .await?;
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(
                        &this,
                        "_telegram_media_size_allowed",
                        Args::new([
                            source.clone(),
                            if world
                                .is_instance(&name, &world.name("builtins:str")?)
                                .await?
                                && world.is_true(&name).await?
                            {
                                {
                                    let mut shown_2 = String::new();
                                    shown_2 += &shown(world, &label, ' ', "").await?;
                                    shown_2.push_str(" '");
                                    shown_2 += &shown(world, &name, ' ', "").await?;
                                    shown_2.push_str("'");
                                    Val::from(shown_2)
                                }
                            } else {
                                label.clone()
                            },
                        ]),
                    )
                    .await?,
            )
            .await?;
            let allowed = part_3;
            let note = part_4;
            if !world.is_true(&allowed).await? {
                world
                    .call(
                        &this,
                        "_note_instead_of_media",
                        Args::new([event.clone(), {
                            let first_5 = note.clone();
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?;
                world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.adapter:logger")
                            .await?,
                        "info",
                        Args::new([
                            text("[Telegram] Skipped oversized user %s (size=%s)"),
                            kind.clone(),
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([source.clone(), text("file_size"), Val::None]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let [part_7, part_8] = unpack(
                world,
                &world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:fetch_telegram_file",
                            Args::new([
                                source.clone(),
                                {
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("user ");
                                    shown_6 += &shown(world, &kind, ' ', "").await?;
                                    Val::from(shown_6)
                                },
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:local_root",
                                    Args::new([this.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?;
            let file_obj = part_7;
            let data = part_8;
            let mut cached_path = Val::None;
            if equal(world, &kind, &text("video")).await? {
                ext = world
                    .call(
                        &this,
                        "_ext_from_path",
                        Args::new([
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([file_obj.clone(), text("file_path"), Val::None]),
                            )
                            .await?,
                            world
                                .look_up("plugins.platforms.telegram.adapter:SUPPORTED_VIDEO_TYPES")
                                .await?,
                            ext.clone(),
                        ]),
                    )
                    .await?;
                cached_path = world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:cache_video_from_bytes_async",
                            Args::new([
                                call(world, "builtins:bytes", Args::new([data.clone()])).await?
                            ])
                            .with("ext", ext.clone()),
                        )
                        .await?,
                    )
                    .await?;
                mime = world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.adapter:SUPPORTED_VIDEO_TYPES")
                            .await?,
                        "get",
                        Args::new([ext.clone(), text("video/mp4")]),
                    )
                    .await?;
            } else {
                cached_path = world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:cache_audio_from_bytes_async",
                            Args::new([
                                call(world, "builtins:bytes", Args::new([data.clone()])).await?
                            ])
                            .with("ext", ext.clone()),
                        )
                        .await?,
                    )
                    .await?;
            }
            world
                .set(&event, "media_urls", list(vec![cached_path.clone()]))
                .await?;
            world
                .set(&event, "media_types", list(vec![mime.clone()]))
                .await?;
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[Telegram] Cached user %s at %s"),
                        kind.clone(),
                        cached_path.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_9.clone());
                done_1 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[Telegram] Failed to cache %s: %s"), kind.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?]).with("exc_info", error_9.clone())).await?;
world.wait(world.call(&this, "_surface_media_cache_failure", Args::new([msg.clone(), event.clone(), label.clone(), e.clone()])).await?).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._cache_inbound_document`
fn telegram_adapter_cache_inbound_document(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let event = locals.take("event");
        let doc = world.get(&msg, "document").await?;
        let mut e = Val::None;
        let mut done_1 = block(async {
let original_filename = { let first_2 = world.get(&doc, "file_name").await?;
if world.is_true(&first_2).await? { first_2 } else { text("") } };
let mut ext = if world.is_true(&original_filename).await? { world.call(&item(world, &call(world, "posixpath:splitext", Args::new([original_filename.clone()])).await?, &Val::Int(1)).await?, "lower", Args::default()).await? } else { text("") };
let doc_mime = world.call(&{ let first_3 = world.get(&doc, "mime_type").await?;
if world.is_true(&first_3).await? { first_3 } else { text("") } }, "lower", Args::default()).await?;
if !world.is_true(&ext).await? && world.is_true(&doc_mime).await? {
ext = world.call(&world.look_up("plugins.platforms.telegram.adapter:_TELEGRAM_IMAGE_MIME_TO_EXT").await?, "get", Args::new([doc_mime.clone(), text("")])).await?;
if !world.is_true(&ext).await? {
ext = world.call(&{ let new_4 = NewDict::default();
let mut each_5 = Each::of(world, &world.call(&world.look_up("plugins.platforms.telegram.adapter:SUPPORTED_DOCUMENT_TYPES").await?, "items", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let [part_7, part_8] = unpack(world, &thing_6).await?;
let k = part_7;
let v = part_8;
new_4.put(v.clone(), k.clone());
}
new_4.done() }, "get", Args::new([doc_mime.clone(), text("")])).await?;
}
}
let display = { let first_11 = original_filename.clone();
if world.is_true(&first_11).await? { first_11 } else { { let first_10 = doc_mime.clone();
if world.is_true(&first_10).await? { first_10 } else { { let first_9 = ext.clone();
if world.is_true(&first_9).await? { first_9 } else { text("unknown") } } } } } };
if !(world.is_true(&world.get(&doc, "file_size").await?).await?) || (ordered(world, &world.get(&doc, "file_size").await?, &world.get(&this, "_max_doc_bytes").await?, std::cmp::Ordering::is_gt).await?) {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[Telegram] Document too large: %s bytes"), world.get(&doc, "file_size").await?])).await?;
return Ok(Flow::Return(world.call(&this, "_note_instead_of_media", Args::new([event.clone(), { let mut shown_12 = String::new();
shown_12.push_str("Document '");
shown_12 += &shown(world, &display, ' ', "").await?;
shown_12.push_str("' is too large or its size could not be verified. Maximum: ");
shown_12 += &shown(world, &op(world, Op::Floor, &world.get(&this, "_max_doc_bytes").await?, &op(world, Op::Mul, &Val::Int(1024), &Val::Int(1024)).await?).await?, ' ', "").await?;
shown_12.push_str(" MB.");
Val::from(shown_12) }])).await?));
}
let mut _unused = Val::None;
if world.is_true(&call(world, "plugins.platforms.telegram.adapter:is_image_document", Args::new([doc.clone()])).await?).await? || (contains(world, &world.look_up("plugins.platforms.telegram.adapter:_TELEGRAM_IMAGE_EXTENSIONS").await?, &ext).await?) {
let [part_13, part_14] = unpack(world, &world.wait(call(world, "plugins.platforms.telegram.adapter:fetch_telegram_file", Args::new([doc.clone(), text("image document"), call(world, "plugins.platforms.telegram.adapter:local_root", Args::new([this.clone()])).await?])).await?).await?).await?;
_unused = part_13;
let image_bytes = part_14;
let image_ext = if contains(world, &world.look_up("plugins.platforms.telegram.adapter:_TELEGRAM_IMAGE_EXTENSIONS").await?, &ext).await? { ext.clone() } else { world.call(&world.look_up("plugins.platforms.telegram.adapter:_TELEGRAM_IMAGE_MIME_TO_EXT").await?, "get", Args::new([doc_mime.clone(), text(".jpg")])).await? };
let mut cached_path = Val::None;
let mut done_15 = block(async {
cached_path = world.wait(call(world, "plugins.platforms.telegram.adapter:cache_image_from_bytes_async", Args::new([call(world, "builtins:bytes", Args::new([image_bytes.clone()])).await?]).with("ext", image_ext.clone())).await?).await?;
Ok(Flow::Next)
}).await;
if let Err(error_16) = &done_15 {
let error_16 = error_16.clone();
if takes(world, &error_16, &world.name("builtins:ValueError")?).await? {
e = Val::from(error_16.clone());
done_15 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[Telegram] Failed to cache image document: %s"), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?]).with("exc_info", error_16.clone())).await?;
return Ok(Flow::Return(world.call(&this, "_note_instead_of_media", Args::new([event.clone(), { let mut shown_17 = String::new();
shown_17.push_str("Image document '");
shown_17 += &shown(world, &display, ' ', "").await?;
shown_17.push_str("' could not be read as an image.");
Val::from(shown_17) }])).await?));
}).await;
}
}
match done_15? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
world.call(&this, "_set_cached_media", Args::new([event.clone(), cached_path.clone(), if world.is_true(&world.call(&doc_mime, "startswith", Args::new([text("image/")])).await?).await? { doc_mime.clone() } else { world.call(&world.look_up("plugins.platforms.telegram.adapter:_TELEGRAM_IMAGE_EXT_TO_MIME").await?, "get", Args::new([image_ext.clone(), text("image/jpeg")])).await? }, world.get(&world.look_up("plugins.platforms.telegram.adapter:MessageType").await?, "PHOTO").await?, text("[Telegram] Cached user image-document at %s")])).await?;
world.wait(world.call(&this, "_route_photo_event", Args::new([msg.clone(), event.clone()])).await?).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
if !world.is_true(&ext).await? && world.is_true(&world.get(&doc, "mime_type").await?).await? {
ext = world.call(&{ let new_18 = NewDict::default();
let mut each_19 = Each::of(world, &world.call(&world.look_up("plugins.platforms.telegram.adapter:SUPPORTED_VIDEO_TYPES").await?, "items", Args::default()).await?).await?;
while let Some(thing_20) = each_19.next(world).await? {
let [part_21, part_22] = unpack(world, &thing_20).await?;
let k = part_21;
let v = part_22;
new_18.put(v.clone(), k.clone());
}
new_18.done() }, "get", Args::new([world.get(&doc, "mime_type").await?, text("")])).await?;
}
if !world.is_true(&ext).await? && world.is_true(&world.get(&doc, "mime_type").await?).await? {
let image_mime_to_ext = NewDict::default().done();
let mut each_23 = Each::of(world, &world.call(&world.look_up("plugins.platforms.telegram.adapter:SUPPORTED_IMAGE_DOCUMENT_TYPES").await?, "items", Args::default()).await?).await?;
while let Some(thing_24) = each_23.next(world).await? {
let [part_25, part_26] = unpack(world, &thing_24).await?;
let ext_2 = part_25;
let mime = part_26;
world.call(&image_mime_to_ext, "setdefault", Args::new([mime.clone(), ext_2.clone()])).await?;
}
ext = world.call(&image_mime_to_ext, "get", Args::new([world.get(&doc, "mime_type").await?, text("")])).await?;
}
if contains(world, &world.look_up("plugins.platforms.telegram.adapter:SUPPORTED_VIDEO_TYPES").await?, &ext).await? {
let [part_27, part_28] = unpack(world, &world.wait(call(world, "plugins.platforms.telegram.adapter:fetch_telegram_file", Args::new([doc.clone(), text("video document"), call(world, "plugins.platforms.telegram.adapter:local_root", Args::new([this.clone()])).await?])).await?).await?).await?;
_unused = part_27;
let video_bytes = part_28;
world.call(&this, "_set_cached_media", Args::new([event.clone(), world.wait(call(world, "plugins.platforms.telegram.adapter:cache_video_from_bytes_async", Args::new([call(world, "builtins:bytes", Args::new([video_bytes.clone()])).await?]).with("ext", ext.clone())).await?).await?, item(world, &world.look_up("plugins.platforms.telegram.adapter:SUPPORTED_VIDEO_TYPES").await?, &ext).await?, world.get(&world.look_up("plugins.platforms.telegram.adapter:MessageType").await?, "VIDEO").await?, text("[Telegram] Cached user video document at %s")])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
let [part_29, part_30] = unpack(world, &world.wait(call(world, "plugins.platforms.telegram.adapter:fetch_telegram_file", Args::new([doc.clone(), text("document"), call(world, "plugins.platforms.telegram.adapter:local_root", Args::new([this.clone()])).await?])).await?).await?).await?;
_unused = part_29;
let raw_bytes = part_30;
let cache_media_bytes_async = world.look_up("gateway.platforms.base:cache_media_bytes_async").await?;
let cached = world.wait(world.call(&cache_media_bytes_async, "__call__", Args::new([raw_bytes.clone()]).with("filename", { let first_33 = original_filename.clone();
if world.is_true(&first_33).await? { first_33 } else { { let mut shown_31 = String::new();
shown_31.push_str("document");
shown_31 += &shown(world, &{ let first_32 = ext.clone();
if world.is_true(&first_32).await? { first_32 } else { text(".bin") } }, ' ', "").await?;
Val::from(shown_31) } } }).with("mime_type", doc_mime.clone())).await?).await?;
if cached.is_none() {
return Ok(Flow::Return(world.call(&this, "_note_instead_of_media", Args::new([event.clone(), { let mut shown_34 = String::new();
shown_34.push_str("Document '");
shown_34 += &shown(world, &display, ' ', "").await?;
shown_34.push_str("' could not be cached.");
Val::from(shown_34) }])).await?));
}
world.set(&event, "media_urls", list(vec![world.get(&cached, "path").await?])).await?;
world.set(&event, "media_types", list(vec![world.get(&cached, "media_type").await?])).await?;
world.set(&event, "media_text_inlined", list(vec![Val::Bool(false)])).await?;
if equal(world, &world.get(&cached, "kind").await?, &text("audio")).await? {
world.set(&event, "message_type", world.get(&world.look_up("plugins.platforms.telegram.adapter:MessageType").await?, "AUDIO").await?).await?;
}
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "info", Args::new([text("[Telegram] Cached user %s at %s (%s)"), world.get(&cached, "kind").await?, world.get(&cached, "path").await?, world.get(&cached, "media_type").await?])).await?;
let max_text_inject_bytes = op(world, Op::Mul, &Val::Int(100), &Val::Int(1024)).await?;
let is_text = { let first_35 = { let first_37 = Val::Bool(contains(world, &world.look_up("plugins.platforms.telegram.adapter:_TEXT_INJECT_EXTENSIONS").await?, &ext).await?);
if world.is_true(&first_37).await? { first_37 } else { world.call(&{ let first_36 = doc_mime.clone();
if world.is_true(&first_36).await? { first_36 } else { text("") } }, "startswith", Args::new([text("text/")])).await? } };
if world.is_true(&first_35).await? { Val::Bool(!(world.is_true(&call(world, "plugins.platforms.telegram.adapter:caption_is_command", Args::new([world.get(&event, "text").await?])).await?).await?)) } else { first_35 } };
if world.is_true(&is_text).await? && (ordered(world, &call(world, "builtins:len", Args::new([raw_bytes.clone()])).await?, &max_text_inject_bytes, std::cmp::Ordering::is_le).await?) {
let mut done_38 = block(async {
let text_content = world.call(&raw_bytes, "decode", Args::new([text("utf-8")])).await?;
let display_name = call(world, "re:sub", Args::new([text("[^\\w.\\- ]"), text("_"), { let first_41 = original_filename.clone();
if world.is_true(&first_41).await? { first_41 } else { { let mut shown_39 = String::new();
shown_39.push_str("document");
shown_39 += &shown(world, &{ let first_40 = ext.clone();
if world.is_true(&first_40).await? { first_40 } else { text(".txt") } }, ' ', "").await?;
Val::from(shown_39) } } }])).await?;
call(world, "plugins.platforms.telegram.adapter:inline_item_text", Args::new([event.clone(), { let mut shown_42 = String::new();
shown_42.push_str("[Content of ");
shown_42 += &shown(world, &display_name, ' ', "").await?;
shown_42.push_str("]:\n");
shown_42 += &shown(world, &text_content, ' ', "").await?;
Val::from(shown_42) }])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_43) = &done_38 {
let error_43 = error_43.clone();
if takes(world, &error_43, &world.name("builtins:UnicodeDecodeError")?).await? {
done_38 = block(async {

Ok(Flow::Next)
}).await;
}
}
match done_38? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
Ok(Flow::Next)
}).await;
        if let Err(error_44) = &done_1 {
            let error_44 = error_44.clone();
            if takes(world, &error_44, &world.name("builtins:Exception")?).await? {
                e = Val::from(error_44.clone());
                done_1 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[Telegram] Failed to cache document: %s"), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?]).with("exc_info", error_44.clone())).await?;
world.wait(world.call(&this, "_surface_media_cache_failure", Args::new([msg.clone(), event.clone(), text("attachment"), e.clone()]).with("display_name", { let first_45 = call(world, "builtins:getattr", Args::new([doc.clone(), text("file_name"), Val::None])).await?;
if world.is_true(&first_45).await? { first_45 } else { Val::None } })).await?).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._handle_media_message`
fn telegram_adapter_handle_media_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let update = locals.take("update");
        let msg = world
            .call(
                &this,
                "_effective_update_message",
                Args::new([update.clone()]),
            )
            .await?;
        if !world.is_true(&msg).await? {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:authorization_ready",
                            Args::new([this.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_is_user_authorized_from_message",
                            Args::new([msg.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            world
                .call(
                    &this,
                    "_log_blocked_user",
                    Args::new([msg.clone()])
                        .with("level", world.look_up("logging:INFO").await?)
                        .with("what", text("media from unauthorized user")),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut clips = Val::None;
        if {
            clips = world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:admit_media",
                        Args::new([this.clone(), msg.clone()]),
                    )
                    .await?,
                )
                .await?;
            clips.clone()
        }
        .is_none()
        {
            if world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_should_observe_unmentioned_group_message",
                            Args::new([msg.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                let event = world
                    .call(
                        &this,
                        "_build_message_event",
                        Args::new([
                            msg.clone(),
                            world
                                .call(&this, "_media_message_type", Args::new([msg.clone()]))
                                .await?,
                        ])
                        .with("update_id", world.get(&update, "update_id").await?),
                    )
                    .await?;
                if world.is_true(&world.get(&msg, "caption").await?).await? {
                    world
                        .set(&event, "text", {
                            let first_1 = world
                                .call(
                                    &this,
                                    "_clean_bot_trigger_text",
                                    Args::new([call(
                                        world,
                                        "plugins.platforms.telegram.adapter:expand_link_entities",
                                        Args::new([msg.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        })
                        .await?;
                }
                world
                    .wait(
                        world
                            .call(
                                &this,
                                "_cache_observed_media",
                                Args::new([msg.clone(), event.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "_observe_unmentioned_group_message",
                        Args::new([msg.clone(), world.get(&event, "message_type").await?])
                            .with("update_id", world.get(&update, "update_id").await?)
                            .with("event", event.clone()),
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        let mut event_2 = world
            .call(
                &this,
                "_build_message_event",
                Args::new([
                    msg.clone(),
                    world
                        .call(&this, "_media_message_type", Args::new([msg.clone()]))
                        .await?,
                ])
                .with("update_id", world.get(&update, "update_id").await?),
            )
            .await?;
        if world.is_true(&world.get(&msg, "caption").await?).await? {
            let group_trigger_text = world
                .look_up("plugins.platforms.telegram.telegram_context:group_trigger_text")
                .await?;
            world
                .set(&event_2, "text", {
                    let first_2 = world
                        .call(
                            &group_trigger_text,
                            "__call__",
                            Args::new([
                                this.clone(),
                                msg.clone(),
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:expand_link_entities",
                                    Args::new([msg.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                })
                .await?;
        }
        if world.is_true(&world.get(&msg, "sticker").await?).await? {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_handle_sticker",
                            Args::new([msg.clone(), event_2.clone()]),
                        )
                        .await?,
                )
                .await?;
            world
                .wait(
                    world
                        .call(
                            &this,
                            "handle_message",
                            Args::new([world
                                .call(
                                    &this,
                                    "_apply_telegram_group_observe_attribution",
                                    Args::new([event_2.clone()]),
                                )
                                .await?]),
                        )
                        .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        event_2 = world
            .call(
                &this,
                "_apply_telegram_group_observe_attribution",
                Args::new([event_2.clone()]),
            )
            .await?;
        call(
            world,
            "plugins.platforms.telegram.adapter:claim_pending_text",
            Args::new([this.clone(), msg.clone(), event_2.clone()]),
        )
        .await?;
        if world.is_true(&world.get(&msg, "photo").await?).await? {
            let mut done_3 = block(async {
let [part_4, part_5] = unpack(world, &world.wait(call(world, "plugins.platforms.telegram.adapter:fetch_telegram_file", Args::new([item(world, &world.get(&msg, "photo").await?, &Val::Int(-1)).await?, text("photo"), call(world, "plugins.platforms.telegram.adapter:local_root", Args::new([this.clone()])).await?])).await?).await?).await?;
let file_obj = part_4;
let image_bytes = part_5;
let ext = world.call(&this, "_ext_from_path", Args::new([world.get(&file_obj, "file_path").await?, list(vec![text(".png"), text(".webp"), text(".gif"), text(".jpeg"), text(".jpg")]), text(".jpg")])).await?;
world.call(&this, "_set_cached_media", Args::new([event_2.clone(), world.wait(call(world, "plugins.platforms.telegram.adapter:cache_image_from_bytes_async", Args::new([call(world, "builtins:bytes", Args::new([image_bytes.clone()])).await?]).with("ext", ext.clone())).await?).await?, { let mut shown_6 = String::new();
shown_6.push_str("image/");
shown_6 += &shown(world, &world.call(&ext, "lstrip", Args::new([text(".")])).await?, ' ', "").await?;
Val::from(shown_6) }, world.get(&event_2, "message_type").await?, text("[Telegram] Cached user photo at %s")])).await?;
world.wait(world.call(&this, "_route_photo_event", Args::new([msg.clone(), event_2.clone()])).await?).await?;
return Ok(Flow::Return(Val::None));
}).await;
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    let e = Val::from(error_7.clone());
                    done_3 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[Telegram] Failed to cache photo: %s"), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?]).with("exc_info", error_7.clone())).await?;
world.wait(world.call(&this, "_surface_media_cache_failure", Args::new([msg.clone(), event_2.clone(), text("photo"), e.clone()])).await?).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world.is_true(&world.get(&msg, "voice").await?).await? {
            world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:cache_inbound_voice",
                        Args::new([this.clone(), msg.clone(), event_2.clone(), clips.clone()]),
                    )
                    .await?,
                )
                .await?;
        } else if world.is_true(&world.get(&msg, "audio").await?).await? {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_cache_inbound_av",
                            Args::new([
                                msg.clone(),
                                event_2.clone(),
                                world.get(&msg, "audio").await?,
                                text("audio file"),
                                text("audio"),
                                text(".mp3"),
                                text("audio/mp3"),
                            ]),
                        )
                        .await?,
                )
                .await?;
        } else {
            let mut video = Val::None;
            if world
                .is_true(&{
                    video = {
                        let first_8 = world.get(&msg, "video").await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([msg.clone(), text("video_note"), Val::None]),
                            )
                            .await?
                        }
                    };
                    video.clone()
                })
                .await?
            {
                world
                    .wait(
                        world
                            .call(
                                &this,
                                "_cache_inbound_av",
                                Args::new([
                                    msg.clone(),
                                    event_2.clone(),
                                    video.clone(),
                                    if world.is_true(&world.get(&msg, "video").await?).await? {
                                        text("video file")
                                    } else {
                                        text("video note")
                                    },
                                    text("video"),
                                    text(".mp4"),
                                    text("video/mp4"),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
            } else if world.is_true(&world.get(&msg, "document").await?).await?
                && world
                    .is_true(
                        &world
                            .wait(
                                world
                                    .call(
                                        &this,
                                        "_cache_inbound_document",
                                        Args::new([msg.clone(), event_2.clone()]),
                                    )
                                    .await?,
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Val::None);
            }
        }
        call(
            world,
            "plugins.platforms.telegram.adapter:absorb_claimed_text",
            Args::new([this.clone(), msg.clone(), event_2.clone()]),
        )
        .await?;
        let media_group_id = call(
            world,
            "builtins:getattr",
            Args::new([msg.clone(), text("media_group_id"), Val::None]),
        )
        .await?;
        if world.is_true(&media_group_id).await? {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_queue_media_group_event",
                            Args::new([
                                call(world, "builtins:str", Args::new([media_group_id.clone()]))
                                    .await?,
                                event_2.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        world
            .wait(
                world
                    .call(&this, "handle_message", Args::new([event_2.clone()]))
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._handle_sticker`
fn telegram_adapter_handle_sticker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let event = locals.take("event");
        let get_cached_description = world
            .look_up("gateway.sticker_cache:get_cached_description")
            .await?;
        let cache_sticker_description_async = world
            .look_up("gateway.sticker_cache:cache_sticker_description_async")
            .await?;
        let build_sticker_injection = world
            .look_up("gateway.sticker_cache:build_sticker_injection")
            .await?;
        let build_animated_sticker_injection = world
            .look_up("gateway.sticker_cache:build_animated_sticker_injection")
            .await?;
        let sticker_vision_prompt = world
            .look_up("gateway.sticker_cache:STICKER_VISION_PROMPT")
            .await?;
        let sticker = world.get(&msg, "sticker").await?;
        let emoji = {
            let first_1 = world.get(&sticker, "emoji").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        let set_name = {
            let first_2 = world.get(&sticker, "set_name").await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("")
            }
        };
        if world
            .is_true(&world.get(&sticker, "is_animated").await?)
            .await?
            || world
                .is_true(&world.get(&sticker, "is_video").await?)
                .await?
        {
            world
                .set(
                    &event,
                    "text",
                    world
                        .call(
                            &build_animated_sticker_injection,
                            "__call__",
                            Args::new([emoji.clone()]),
                        )
                        .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        let cached = world
            .call(
                &get_cached_description,
                "__call__",
                Args::new([world.get(&sticker, "file_unique_id").await?]),
            )
            .await?;
        if world.is_true(&cached).await? {
            world
                .set(
                    &event,
                    "text",
                    world
                        .call(
                            &build_sticker_injection,
                            "__call__",
                            Args::new([
                                item(world, &cached, &text("description")).await?,
                                world
                                    .call(&cached, "get", Args::new([text("emoji"), emoji.clone()]))
                                    .await?,
                                world
                                    .call(
                                        &cached,
                                        "get",
                                        Args::new([text("set_name"), set_name.clone()]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[Telegram] Sticker cache hit: %s"),
                        world.get(&sticker, "file_unique_id").await?,
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let fallback = if world.is_true(&emoji).await? {
            {
                let mut shown_3 = String::new();
                shown_3.push_str("a sticker with emoji ");
                shown_3 += &shown(world, &emoji, ' ', "").await?;
                Val::from(shown_3)
            }
        } else {
            text("a sticker")
        };
        let mut done_4 = block(async {
            let [part_5, part_6] = unpack(
                world,
                &world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.adapter:fetch_telegram_file",
                            Args::new([
                                sticker.clone(),
                                text("sticker"),
                                call(
                                    world,
                                    "plugins.platforms.telegram.adapter:local_root",
                                    Args::new([this.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?;
            let _unused = part_5;
            let image_bytes = part_6;
            let cached_path = world
                .wait(
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:cache_image_from_bytes_async",
                        Args::new([call(
                            world,
                            "builtins:bytes",
                            Args::new([image_bytes.clone()]),
                        )
                        .await?])
                        .with("ext", text(".webp")),
                    )
                    .await?,
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.adapter:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[Telegram] Analyzing sticker at %s"),
                        cached_path.clone(),
                    ]),
                )
                .await?;
            let vision_analyze_tool = world
                .look_up("tools.vision_tools:vision_analyze_tool")
                .await?;
            world.call(&this, "_accept_update", Args::default()).await?;
            let result = call(
                world,
                "json:loads",
                Args::new([world
                    .wait(
                        world
                            .call(
                                &vision_analyze_tool,
                                "__call__",
                                Args::default()
                                    .with("image_url", cached_path.clone())
                                    .with("user_prompt", sticker_vision_prompt.clone()),
                            )
                            .await?,
                    )
                    .await?]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(&result, "get", Args::new([text("success")]))
                        .await?,
                )
                .await?
            {
                let description = world
                    .call(
                        &result,
                        "get",
                        Args::new([text("analysis"), text("a sticker")]),
                    )
                    .await?;
                world
                    .wait(
                        world
                            .call(
                                &cache_sticker_description_async,
                                "__call__",
                                Args::new([
                                    world.get(&sticker, "file_unique_id").await?,
                                    description.clone(),
                                    emoji.clone(),
                                    set_name.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                world
                    .set(
                        &event,
                        "text",
                        world
                            .call(
                                &build_sticker_injection,
                                "__call__",
                                Args::new([description.clone(), emoji.clone(), set_name.clone()]),
                            )
                            .await?,
                    )
                    .await?;
            } else {
                world
                    .set(
                        &event,
                        "text",
                        world
                            .call(
                                &build_sticker_injection,
                                "__call__",
                                Args::new([fallback.clone(), emoji.clone(), set_name.clone()]),
                            )
                            .await?,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_4 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_7.clone());
                done_4 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "warning", Args::new([text("[Telegram] Sticker analysis error: %s"), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?]).with("exc_info", error_7.clone())).await?;
world.set(&event, "text", world.call(&build_sticker_injection, "__call__", Args::new([fallback.clone(), emoji.clone(), set_name.clone()])).await?).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._reload_dm_topics_from_config`
fn telegram_adapter_reload_dm_topics_from_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let dm_topics = world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &world
                                                .call(&load_config, "__call__", Args::default())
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
                    Args::new([text("dm_topics"), list(vec![])]),
                )
                .await?;
            if !world.is_true(&dm_topics).await? {
                let value_2 = list(vec![]);
                world
                    .set(&this, "_dm_topics_config", value_2.clone())
                    .await?;
                let new_3 = value_2.clone();
                put_item(
                    world,
                    &world.get(&this, "config.extra").await?,
                    &text("dm_topics"),
                    new_3,
                )
                .await?;
                world
                    .set(
                        &this,
                        "_dm_topic_chat_ids",
                        call(world, "builtins:set", Args::default()).await?,
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let value_4 = dm_topics.clone();
            world
                .set(&this, "_dm_topics_config", value_4.clone())
                .await?;
            let new_5 = value_4.clone();
            put_item(
                world,
                &world.get(&this, "config.extra").await?,
                &text("dm_topics"),
                new_5,
            )
            .await?;
            world
                .set(
                    &this,
                    "_dm_topic_chat_ids",
                    set(world, {
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &dm_topics).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let chat_entry_2 = thing_8;
                            if !(contains(world, &chat_entry_2, &text("chat_id")).await?) {
                                continue;
                            }
                            all_6.push(
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new(
                                        [item(world, &chat_entry_2, &text("chat_id")).await?],
                                    ),
                                )
                                .await?,
                            );
                        }
                        all_6
                    })
                    .await?,
                )
                .await?;
            let mut t = Val::None;
            let mut tid = Val::None;
            let mut name = Val::None;
            let mut each_9 = Each::of(world, &dm_topics).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let chat_entry = thing_10;
                let cid = world
                    .call(&chat_entry, "get", Args::new([text("chat_id")]))
                    .await?;
                if !world.is_true(&cid).await? {
                    continue;
                }
                let mut each_11 = Each::of(
                    world,
                    &world
                        .call(
                            &chat_entry,
                            "get",
                            Args::new([text("topics"), list(vec![])]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    t = thing_12;
                    tid = world
                        .call(&t, "get", Args::new([text("thread_id")]))
                        .await?;
                    name = world.call(&t, "get", Args::new([text("name")])).await?;
                    if world.is_true(&tid).await?
                        && world.is_true(&name).await?
                        && (!contains(world, &world.get(&this, "_dm_topics").await?, &{
                            let mut shown_16 = String::new();
                            shown_16 += &shown(world, &cid, ' ', "").await?;
                            shown_16.push_str(":");
                            shown_16 += &shown(world, &name, ' ', "").await?;
                            Val::from(shown_16)
                        })
                        .await?)
                    {
                        let new_13 = call(world, "builtins:int", Args::new([tid.clone()])).await?;
                        put_item(
                            world,
                            &world.get(&this, "_dm_topics").await?,
                            &{
                                let mut shown_14 = String::new();
                                shown_14 += &shown(world, &cid, ' ', "").await?;
                                shown_14.push_str(":");
                                shown_14 += &shown(world, &name, ' ', "").await?;
                                Val::from(shown_14)
                            },
                            new_13,
                        )
                        .await?;
                        world
                            .call(
                                &world
                                    .look_up("plugins.platforms.telegram.adapter:logger")
                                    .await?,
                                "info",
                                Args::new([
                                    text(
                                        "[%s] Hot-loaded DM topic from config: %s -> thread_id=%s",
                                    ),
                                    world.get(&this, "name").await?,
                                    {
                                        let mut shown_15 = String::new();
                                        shown_15 += &shown(world, &cid, ' ', "").await?;
                                        shown_15.push_str(":");
                                        shown_15 += &shown(world, &name, ' ', "").await?;
                                        Val::from(shown_15)
                                    },
                                    tid.clone(),
                                ]),
                            )
                            .await?;
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_1 {
            let error_17 = error_17.clone();
            if takes(world, &error_17, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_17.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.adapter:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] Failed to reload dm_topics from config: %s"),
                                world.get(&this, "name").await?,
                                e.clone(),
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
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._get_dm_topic_info`
fn telegram_adapter_get_dm_topic_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.shared("chat_id");
        let thread_id = locals.take("thread_id");
        if !world.is_true(&thread_id).await? {
            return Ok(Val::None);
        }
        let thread_id_int =
            Shared::of(call(world, "builtins:int", Args::new([thread_id.clone()])).await?);
        let lookup = world.closure("plugins.platforms.telegram.adapter:TelegramAdapter._get_dm_topic_info.<locals>._lookup", &[], telegram_adapter_get_dm_topic_info_lookup, vec![], &[("chat_id", &chat_id), ("self", &this), ("thread_id_int", &thread_id_int)]);
        let found = world.call(&lookup, "__call__", Args::default()).await?;
        if !found.is_none() {
            return Ok(found.clone());
        }
        world
            .call(
                &this.get(),
                "_reload_dm_topics_from_config",
                Args::default(),
            )
            .await?;
        world.call(&lookup, "__call__", Args::default()).await
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._get_dm_topic_info.<locals>._lookup`
fn telegram_adapter_get_dm_topic_info_lookup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat_id = locals.shared("chat_id");
        let this = locals.shared("self");
        let thread_id_int = locals.shared("thread_id_int");
        let mut topic_name = Val::None;
        let mut chat_entry = Val::None;
        let mut t = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&this.get(), "_dm_topics").await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let cached_tid = part_4;
            if (equal(world, &cached_tid, &thread_id_int.get()).await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &key,
                                "startswith",
                                Args::new([{
                                    let mut shown_10 = String::new();
                                    shown_10 += &shown(world, &chat_id.get(), ' ', "").await?;
                                    shown_10.push_str(":");
                                    Val::from(shown_10)
                                }]),
                            )
                            .await?,
                    )
                    .await?
            {
                topic_name = item(
                    world,
                    &world
                        .call(&key, "split", Args::new([text(":"), Val::Int(1)]))
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                let mut each_5 =
                    Each::of(world, &world.get(&this.get(), "_dm_topics_config").await?).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    chat_entry = thing_6;
                    if equal(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&chat_entry, "get", Args::new([text("chat_id")]))
                                .await?]),
                        )
                        .await?,
                        &chat_id.get(),
                    )
                    .await?
                    {
                        let mut each_7 = Each::of(
                            world,
                            &world
                                .call(
                                    &chat_entry,
                                    "get",
                                    Args::new([text("topics"), list(vec![])]),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            t = thing_8;
                            if equal(
                                world,
                                &world.call(&t, "get", Args::new([text("name")])).await?,
                                &topic_name,
                            )
                            .await?
                            {
                                return Ok(t.clone());
                            }
                        }
                    }
                }
                return Ok({
                    let new_9 = NewDict::default();
                    new_9.put(text("name"), topic_name.clone());
                    new_9.done()
                });
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._resolve_topic_binding`
fn telegram_adapter_resolve_topic_binding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let chat_type = locals.take("chat_type");
        let thread_id_str = locals.take("thread_id_str");
        let chat = world.get(&message, "chat").await?;
        let mut chat_topic = Val::None;
        let mut topic_skill = Val::None;
        if (equal(world, &chat_type, &text("dm")).await?) && world.is_true(&thread_id_str).await? {
            let topic_info = world
                .call(
                    &this,
                    "_get_dm_topic_info",
                    Args::new([
                        call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&chat, "id").await?]),
                        )
                        .await?,
                        thread_id_str.clone(),
                    ]),
                )
                .await?;
            if world.is_true(&topic_info).await? {
                chat_topic = world
                    .call(&topic_info, "get", Args::new([text("name")]))
                    .await?;
                topic_skill = world
                    .call(&topic_info, "get", Args::new([text("skill")]))
                    .await?;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([message.clone(), text("forum_topic_created")]),
                    )
                    .await?,
                )
                .await?
                && world
                    .is_true(&world.get(&message, "forum_topic_created").await?)
                    .await?
            {
                let created_name = world.get(&message, "forum_topic_created.name").await?;
                if world.is_true(&created_name).await? {
                    world
                        .call(
                            &this,
                            "_cache_dm_topic_from_message",
                            Args::new([
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([world.get(&chat, "id").await?]),
                                )
                                .await?,
                                thread_id_str.clone(),
                                created_name.clone(),
                            ]),
                        )
                        .await?;
                    if !world.is_true(&chat_topic).await? {
                        chat_topic = created_name.clone();
                    }
                }
            }
        } else if (equal(world, &chat_type, &text("group")).await?)
            && world.is_true(&thread_id_str).await?
        {
            let group_topics_config = world
                .call(
                    &world.get(&this, "config.extra").await?,
                    "get",
                    Args::new([text("group_topics"), list(vec![])]),
                )
                .await?;
            let mut group_topics_iter = Val::None;
            if world
                .is_instance(&group_topics_config, &world.name("builtins:dict")?)
                .await?
            {
                group_topics_iter = list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(&group_topics_config, "items", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let cfg_chat_id = part_4;
                        let topics_2 = part_5;
                        all_1.push({
                            let new_6 = NewDict::default();
                            new_6.put(text("chat_id"), cfg_chat_id.clone());
                            new_6.put(text("topics"), topics_2.clone());
                            new_6.done()
                        });
                    }
                    all_1
                });
            } else if world
                .is_instance(&group_topics_config, &world.name("builtins:list")?)
                .await?
            {
                group_topics_iter = list({
                    let mut all_7 = Vec::new();
                    let mut each_8 = Each::of(world, &group_topics_config).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let entry = thing_9;
                        if !(world
                            .is_instance(&entry, &world.name("builtins:dict")?)
                            .await?)
                        {
                            continue;
                        }
                        all_7.push(entry.clone());
                    }
                    all_7
                });
            } else {
                group_topics_iter = list(vec![]);
            }
            let mut topic = Val::None;
            let mut tid = Val::None;
            let mut each_10 = Each::of(world, &group_topics_iter).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let chat_entry = thing_11;
                if !equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(&chat_entry, "get", Args::new([text("chat_id"), text("")]))
                            .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&chat, "id").await?]),
                    )
                    .await?,
                )
                .await?
                {
                    continue;
                }
                let topics = world
                    .call(
                        &chat_entry,
                        "get",
                        Args::new([text("topics"), list(vec![])]),
                    )
                    .await?;
                let mut each_12 = Each::of(
                    world,
                    &if world
                        .is_instance(&topics, &world.name("builtins:list")?)
                        .await?
                    {
                        topics.clone()
                    } else {
                        list(vec![])
                    },
                )
                .await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    topic = thing_13;
                    if !(world
                        .is_instance(&topic, &world.name("builtins:dict")?)
                        .await?)
                    {
                        continue;
                    }
                    tid = world
                        .call(&topic, "get", Args::new([text("thread_id")]))
                        .await?;
                    if !tid.is_none()
                        && (equal(
                            world,
                            &call(world, "builtins:str", Args::new([tid.clone()])).await?,
                            &thread_id_str,
                        )
                        .await?)
                    {
                        chat_topic = world.call(&topic, "get", Args::new([text("name")])).await?;
                        topic_skill = world
                            .call(&topic, "get", Args::new([text("skill")]))
                            .await?;
                        break;
                    }
                }
                break;
            }
        }
        Ok(Val::tuple([chat_topic.clone(), topic_skill.clone()]))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._reactions_enabled`
fn telegram_adapter_reactions_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let configured = call(
            world,
            "plugins.platforms.telegram.adapter:_extra_or_secret",
            Args::new([
                world.get(&this, "config.extra").await?,
                text("reactions"),
                text("TELEGRAM_REACTIONS"),
                Val::None,
            ]),
        )
        .await?;
        if configured.is_none() {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !contains(
                world,
                &set(world, vec![text("false"), text("0"), text("no")]).await?,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([configured.clone()])).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `plugins.platforms.telegram.adapter:TelegramAdapter._set_reaction`
fn telegram_adapter_set_reaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chat_id = locals.take("chat_id");
        let message_id = locals.take("message_id");
        let emoji = locals.take("emoji");
        if !(world.is_true(&world.get(&this, "_bot").await?).await?) {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
world.wait(world.call(&world.get(&this, "_bot").await?, "set_message_reaction", Args::default().with("chat_id", call(world, "plugins.platforms.telegram.adapter:normalize_telegram_chat_id", Args::new([chat_id.clone()])).await?).with("message_id", call(world, "builtins:int", Args::new([message_id.clone()])).await?).with("reaction", emoji.clone())).await?).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
if emoji.is_none() {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "debug", Args::new([text("[%s] clear reactions failed: %s"), world.get(&this, "name").await?, call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?])).await?;
}
else {
world.call(&world.look_up("plugins.platforms.telegram.adapter:logger").await?, "debug", Args::new([text("[%s] set_message_reaction failed (%s): %s"), world.get(&this, "name").await?, emoji.clone(), call(world, "plugins.platforms.telegram.adapter:_redact_telegram_error_text", Args::new([e.clone()])).await?])).await?;
}
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:_build_adapter`
fn build_adapter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let adapter = call(
            world,
            "plugins.platforms.telegram.adapter:TelegramAdapter",
            Args::new([config.clone()]),
        )
        .await?;
        let mut done_1 = block(async {
            world
                .set(
                    &adapter,
                    "_notifications_mode",
                    call(
                        world,
                        "plugins.platforms.telegram.adapter:resolve_notifications_mode",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .set(&adapter, "_notifications_mode", text("important"))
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
        Ok(adapter.clone())
    })
}

/// `plugins.platforms.telegram.adapter:_apply_yaml_config`
fn apply_yaml_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let yaml_cfg = locals.take("yaml_cfg");
        let telegram_cfg = locals.shared("telegram_cfg");
        let json = world.look_up("json").await?;
        let yaml_env_setter = world
            .look_up("gateway.platforms._shared:yaml_env_setter")
            .await?;
        let extras = Shared::of(NewDict::default().done());
        let set_env = Shared::of(
            world
                .call(&yaml_env_setter, "__call__", Args::default())
                .await?,
        );
        let bridge_lower = world.closure(
            "plugins.platforms.telegram.adapter:_apply_yaml_config.<locals>._bridge_lower",
            &[],
            apply_yaml_config_bridge_lower,
            vec![
                Param {
                    name: "key",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "env",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("_set_env", &set_env),
                ("extras", &extras),
                ("telegram_cfg", &telegram_cfg),
            ],
        );
        let bridge_gate = world.closure(
            "plugins.platforms.telegram.adapter:_apply_yaml_config.<locals>._bridge_gate",
            &[],
            apply_yaml_config_bridge_gate,
            vec![
                Param {
                    name: "key",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "env",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "value",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "seed_extra",
                    kind: "=",
                    default: Some(Val::Bool(false)),
                },
            ],
            &[("_set_env", &set_env), ("extras", &extras)],
        );
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("disable_topic_auto_rename"),
                text("dm_topic_auto_transfer"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let topic_key = thing_2;
            if contains(world, &telegram_cfg.get(), &topic_key).await? {
                world
                    .call(
                        &extras.get(),
                        "setdefault",
                        Args::new([
                            topic_key.clone(),
                            item(world, &telegram_cfg.get(), &topic_key).await?,
                        ]),
                    )
                    .await?;
            }
        }
        let effective_rm = world
            .call(
                &telegram_cfg.get(),
                "get",
                Args::new([
                    text("require_mention"),
                    world
                        .call(&yaml_cfg, "get", Args::new([text("require_mention")]))
                        .await?,
                ]),
            )
            .await?;
        if !effective_rm.is_none() {
            world
                .call(
                    &set_env.get(),
                    "__call__",
                    Args::new([
                        text("TELEGRAM_REQUIRE_MENTION"),
                        world
                            .call(
                                &call(world, "builtins:str", Args::new([effective_rm.clone()]))
                                    .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        if contains(world, &telegram_cfg.get(), &text("mention_patterns")).await? {
            world
                .call(
                    &set_env.get(),
                    "__call__",
                    Args::new([
                        text("TELEGRAM_MENTION_PATTERNS"),
                        world
                            .call(
                                &json,
                                "dumps",
                                Args::new([item(
                                    world,
                                    &telegram_cfg.get(),
                                    &text("mention_patterns"),
                                )
                                .await?]),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        let mut key = Val::None;
        let mut env = Val::None;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("exclusive_bot_mentions"),
                    text("TELEGRAM_EXCLUSIVE_BOT_MENTIONS"),
                ]),
                Val::tuple([text("allow_bots"), text("TELEGRAM_ALLOW_BOTS")]),
                Val::tuple([
                    text("bots_require_mention"),
                    text("TELEGRAM_BOTS_REQUIRE_MENTION"),
                ]),
                Val::tuple([text("guest_mode"), text("TELEGRAM_GUEST_MODE")]),
                Val::tuple([
                    text("observe_unmentioned_group_messages"),
                    text("TELEGRAM_OBSERVE_UNMENTIONED_GROUP_MESSAGES"),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            key = part_5;
            env = part_6;
            world
                .call(
                    &bridge_lower,
                    "__call__",
                    Args::new([key.clone(), env.clone()]),
                )
                .await?;
        }
        let mut each_7 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("free_response_chats"),
                    text("TELEGRAM_FREE_RESPONSE_CHATS"),
                    Val::Bool(true),
                ]),
                Val::tuple([
                    text("free_response_topics"),
                    text("TELEGRAM_FREE_RESPONSE_TOPICS"),
                    Val::Bool(false),
                ]),
                Val::tuple([
                    text("allowed_chats"),
                    text("TELEGRAM_ALLOWED_CHATS"),
                    Val::Bool(false),
                ]),
                Val::tuple([
                    text("allowed_topics"),
                    text("TELEGRAM_ALLOWED_TOPICS"),
                    Val::Bool(false),
                ]),
                Val::tuple([
                    text("ignored_threads"),
                    text("TELEGRAM_IGNORED_THREADS"),
                    Val::Bool(true),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10, part_11] = unpack(world, &thing_8).await?;
            key = part_9;
            env = part_10;
            let seed = part_11;
            world
                .call(
                    &bridge_gate,
                    "__call__",
                    Args::new([
                        key.clone(),
                        env.clone(),
                        world
                            .call(&telegram_cfg.get(), "get", Args::new([key.clone()]))
                            .await?,
                    ])
                    .with("seed_extra", seed.clone()),
                )
                .await?;
        }
        world
            .call(
                &bridge_lower,
                "__call__",
                Args::new([text("reactions"), text("TELEGRAM_REACTIONS")]),
            )
            .await?;
        if contains(world, &telegram_cfg.get(), &text("proxy_url")).await? {
            world
                .call(
                    &extras.get(),
                    "setdefault",
                    Args::new([
                        text("proxy_url"),
                        world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([item(
                                        world,
                                        &telegram_cfg.get(),
                                        &text("proxy_url"),
                                    )
                                    .await?]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &set_env.get(),
                    "__call__",
                    Args::new([
                        text("TELEGRAM_PROXY"),
                        world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([item(
                                        world,
                                        &telegram_cfg.get(),
                                        &text("proxy_url"),
                                    )
                                    .await?]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        let telegram_extra = if world
            .is_instance(
                &world
                    .call(&telegram_cfg.get(), "get", Args::new([text("extra")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&telegram_cfg.get(), "get", Args::new([text("extra")]))
                .await?
        } else {
            NewDict::default().done()
        };
        let telegram_rtm = if contains(world, &telegram_cfg.get(), &text("reply_to_mode")).await? {
            item(world, &telegram_cfg.get(), &text("reply_to_mode")).await?
        } else {
            world
                .call(&telegram_extra, "get", Args::new([text("reply_to_mode")]))
                .await?
        };
        if !telegram_rtm.is_none() {
            world
                .call(
                    &set_env.get(),
                    "__call__",
                    Args::new([
                        text("TELEGRAM_REPLY_TO_MODE"),
                        if matches!(telegram_rtm.clone(), Val::Bool(false)) {
                            text("off")
                        } else {
                            world
                                .call(
                                    &call(world, "builtins:str", Args::new([telegram_rtm.clone()]))
                                        .await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?
                        },
                    ]),
                )
                .await?;
        }
        world
            .call(
                &bridge_gate,
                "__call__",
                Args::new([
                    text("allow_from"),
                    text("TELEGRAM_ALLOWED_USERS"),
                    world
                        .call(&telegram_cfg.get(), "get", Args::new([text("allow_from")]))
                        .await?,
                ]),
            )
            .await?;
        world
            .call(
                &bridge_gate,
                "__call__",
                Args::new([
                    text("group_allow_from"),
                    text("TELEGRAM_GROUP_ALLOWED_USERS"),
                    {
                        let first_12 = world
                            .call(
                                &telegram_cfg.get(),
                                "get",
                                Args::new([text("group_allow_from")]),
                            )
                            .await?;
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            world
                                .call(
                                    &telegram_extra,
                                    "get",
                                    Args::new([text("group_allow_from")]),
                                )
                                .await?
                        }
                    },
                ]),
            )
            .await?;
        world
            .call(
                &bridge_gate,
                "__call__",
                Args::new([
                    text("group_allowed_chats"),
                    text("TELEGRAM_GROUP_ALLOWED_CHATS"),
                    {
                        let first_13 = world
                            .call(
                                &telegram_cfg.get(),
                                "get",
                                Args::new([text("group_allowed_chats")]),
                            )
                            .await?;
                        if world.is_true(&first_13).await? {
                            first_13
                        } else {
                            world
                                .call(
                                    &telegram_extra,
                                    "get",
                                    Args::new([text("group_allowed_chats")]),
                                )
                                .await?
                        }
                    },
                ]),
            )
            .await?;
        let mut each_14 = Each::of(
            world,
            &Val::tuple([
                text("guest_mode"),
                text("disable_link_previews"),
                text("observe_unmentioned_group_messages"),
                text("free_response_topics"),
            ]),
        )
        .await?;
        while let Some(thing_15) = each_14.next(world).await? {
            let key_2 = thing_15;
            if contains(world, &telegram_cfg.get(), &key_2).await? {
                world
                    .call(
                        &extras.get(),
                        "setdefault",
                        Args::new([
                            key_2.clone(),
                            item(world, &telegram_cfg.get(), &key_2).await?,
                        ]),
                    )
                    .await?;
            }
        }
        let generic_merge_keys = set(
            world,
            vec![
                text("reply_prefix"),
                text("reply_in_thread"),
                text("reply_to_mode"),
                text("unauthorized_dm_behavior"),
                text("notice_delivery"),
                text("require_mention"),
                text("channel_skill_bindings"),
                text("channel_prompts"),
                text("gateway_restart_notification"),
                text("allow_from"),
                text("allow_admin_from"),
                text("dm_policy"),
                text("group_policy"),
            ],
        )
        .await?;
        let mut each_16 = Each::of(
            world,
            &world
                .call(&telegram_extra, "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let [part_18, part_19] = unpack(world, &thing_17).await?;
            let k = part_18;
            let v = part_19;
            if !contains(world, &generic_merge_keys, &k).await? {
                world
                    .call(
                        &extras.get(),
                        "setdefault",
                        Args::new([k.clone(), v.clone()]),
                    )
                    .await?;
            }
        }
        Ok({
            let first_20 = extras.get();
            if world.is_true(&first_20).await? {
                first_20
            } else {
                Val::None
            }
        })
    })
}

/// `plugins.platforms.telegram.adapter:_apply_yaml_config.<locals>._bridge_lower`
fn apply_yaml_config_bridge_lower(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let env = locals.take("env");
        let set_env = locals.shared("_set_env");
        let extras = locals.shared("extras");
        let telegram_cfg = locals.shared("telegram_cfg");
        if contains(world, &telegram_cfg.get(), &key).await? {
            world
                .call(
                    &extras.get(),
                    "setdefault",
                    Args::new([key.clone(), item(world, &telegram_cfg.get(), &key).await?]),
                )
                .await?;
            world
                .call(
                    &set_env.get(),
                    "__call__",
                    Args::new([
                        env.clone(),
                        world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([item(world, &telegram_cfg.get(), &key).await?]),
                                )
                                .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.adapter:_apply_yaml_config.<locals>._bridge_gate`
fn apply_yaml_config_bridge_gate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let env = locals.take("env");
        let value = locals.take("value");
        let seed_extra = locals.take("seed_extra");
        let set_env = locals.shared("_set_env");
        let extras = locals.shared("extras");
        if value.is_none() {
            return Ok(Val::None);
        }
        if world.is_true(&seed_extra).await? {
            world
                .call(
                    &extras.get(),
                    "setdefault",
                    Args::new([key.clone(), value.clone()]),
                )
                .await?;
        }
        world
            .call(
                &set_env.get(),
                "__call__",
                Args::new([env.clone(), value.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.adapter:_await_with_thread_deadline",
        await_with_thread_deadline
    ),
    code!(
        "plugins.platforms.telegram.adapter:_shutdown_abandoned_app",
        shutdown_abandoned_app
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._normalize_chat_type",
        telegram_adapter_normalize_chat_type
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_callback_user_authorized",
        telegram_adapter_is_callback_user_authorized
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._should_pass_unauthorized_dm_for_pairing",
        telegram_adapter_should_pass_unauthorized_dm_for_pairing
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_user_authorized_from_message",
        telegram_adapter_is_user_authorized_from_message
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._message_thread_id_for_send",
        telegram_adapter_message_thread_id_for_send
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_with_dm_topic_reply_anchor_retry",
        telegram_adapter_send_with_dm_topic_reply_anchor_retry
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._drain_polling_connections",
        telegram_adapter_drain_polling_connections
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._bounded_request_step",
        telegram_adapter_bounded_request_step
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._orphan_and_rebuild_polling_client",
        telegram_adapter_orphan_and_rebuild_polling_client
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._record_polling_progress",
        telegram_adapter_record_polling_progress
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._observe_polling_request_result",
        telegram_adapter_observe_polling_request_result
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._record_updates_received",
        telegram_adapter_record_updates_received
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._drain_general_connections_after_pool_timeout",
        telegram_adapter_drain_general_connections_after_pool_timeout
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._spawn_polling_recovery",
        telegram_adapter_spawn_polling_recovery
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._delete_webhook_best_effort",
        telegram_adapter_delete_webhook_best_effort
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._await_cold_start_readiness",
        telegram_adapter_await_cold_start_readiness
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_resilient",
        telegram_adapter_start_polling_resilient
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._stop_updater_or_go_fatal",
        telegram_adapter_stop_updater_or_go_fatal
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_polling_network_error",
        telegram_adapter_handle_polling_network_error
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._check_ingress_dispatch_stall",
        telegram_adapter_check_ingress_dispatch_stall
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._check_polling_stall",
        telegram_adapter_check_polling_stall
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._verify_polling_after_reconnect",
        telegram_adapter_verify_polling_after_reconnect
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_polling_conflict",
        telegram_adapter_handle_polling_conflict
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._create_dm_topic",
        telegram_adapter_create_dm_topic
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.rename_dm_topic",
        telegram_adapter_rename_dm_topic
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._persist_dm_topic_thread_id",
        telegram_adapter_persist_dm_topic_thread_id
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._setup_dm_topics",
        telegram_adapter_setup_dm_topics
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._register_command_menu",
        telegram_adapter_register_command_menu
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._bot_commands",
        telegram_adapter_bot_commands
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._menu_fingerprint",
        telegram_adapter_menu_fingerprint
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._run_post_connect_housekeeping",
        telegram_adapter_run_post_connect_housekeeping
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._on_platform_update",
        telegram_adapter_on_platform_update
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._build_ptb_requests",
        telegram_adapter_build_ptb_requests
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._initialize_app_with_retries",
        telegram_adapter_initialize_app_with_retries
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cold_boot_drop_pending",
        telegram_adapter_cold_boot_drop_pending
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._start_polling_mode",
        telegram_adapter_start_polling_mode
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._set_status_indicator",
        telegram_adapter_set_status_indicator
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cancel_pending_delivery_tasks",
        telegram_adapter_cancel_pending_delivery_tasks
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._await_disconnect_step",
        telegram_adapter_await_disconnect_step
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._retrigger_typing",
        telegram_adapter_retrigger_typing
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send",
        telegram_adapter_send
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_or_update_status",
        telegram_adapter_send_or_update_status
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_overflow_continuation",
        telegram_adapter_send_overflow_continuation
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_draft",
        telegram_adapter_send_draft
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_message_with_thread_fallback",
        telegram_adapter_send_message_with_thread_fallback
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_control_message",
        telegram_adapter_send_control_message
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_update_prompt",
        telegram_adapter_send_update_prompt
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._send_exec_approval_prompt",
        telegram_adapter_send_exec_approval_prompt
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_slash_confirm",
        telegram_adapter_send_slash_confirm
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_clarify",
        telegram_adapter_send_clarify
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_model_picker",
        telegram_adapter_send_model_picker
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_choice_picker",
        telegram_adapter_send_choice_picker
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_choice_picker_callback",
        telegram_adapter_handle_choice_picker_callback
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_model_picker_callback",
        telegram_adapter_handle_model_picker_callback
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_inline_query",
        telegram_adapter_handle_inline_query
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_callback_query",
        telegram_adapter_handle_callback_query
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_voice",
        telegram_adapter_send_voice
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_multiple_images",
        telegram_adapter_send_multiple_images
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_document",
        telegram_adapter_send_document
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._record_typing_cooldown",
        telegram_adapter_record_typing_cooldown
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._chat_send_lock",
        telegram_adapter_chat_send_lock
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._chat_outbound_slot_remaining",
        telegram_adapter_chat_outbound_slot_remaining
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._hold_chat_outbound_slot",
        telegram_adapter_hold_chat_outbound_slot
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.send_typing",
        telegram_adapter_send_typing
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.get_chat_info",
        telegram_adapter_get_chat_info
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.format_message",
        telegram_adapter_format_message
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._telegram_is_free_response_topic",
        telegram_adapter_telegram_is_free_response_topic
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._chat_type_str",
        telegram_adapter_chat_type_str
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_group_chat",
        telegram_adapter_is_group_chat
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._effective_message_thread_id",
        telegram_adapter_effective_message_thread_id
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._note_bot_username",
        telegram_adapter_note_bot_username
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._refresh_bot_identity",
        telegram_adapter_refresh_bot_identity
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_guest_mention",
        telegram_adapter_is_guest_mention
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._should_observe_unmentioned_group_message",
        telegram_adapter_should_observe_unmentioned_group_message
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._telegram_group_observe_channel_prompt",
        telegram_adapter_telegram_group_observe_channel_prompt
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._download_observed_media",
        telegram_adapter_download_observed_media
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._surface_media_cache_failure",
        telegram_adapter_surface_media_cache_failure
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._observe_unmentioned_group_message",
        telegram_adapter_observe_unmentioned_group_message
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._ensure_forum_commands",
        telegram_adapter_ensure_forum_commands
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_location_message",
        telegram_adapter_handle_location_message
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._flush_buffered",
        telegram_adapter_flush_buffered
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._text_batch_delay_for",
        telegram_adapter_text_batch_delay_for
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._flush_text_batch",
        telegram_adapter_flush_text_batch
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._photo_batch_key",
        telegram_adapter_photo_batch_key
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._flush_photo_batch",
        telegram_adapter_flush_photo_batch
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._route_photo_event",
        telegram_adapter_route_photo_event
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cache_inbound_av",
        telegram_adapter_cache_inbound_av
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._cache_inbound_document",
        telegram_adapter_cache_inbound_document
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_media_message",
        telegram_adapter_handle_media_message
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_sticker",
        telegram_adapter_handle_sticker
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._reload_dm_topics_from_config",
        telegram_adapter_reload_dm_topics_from_config
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._get_dm_topic_info",
        telegram_adapter_get_dm_topic_info
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._resolve_topic_binding",
        telegram_adapter_resolve_topic_binding
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._reactions_enabled",
        telegram_adapter_reactions_enabled
    ),
    code!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._set_reaction",
        telegram_adapter_set_reaction
    ),
    code!(
        "plugins.platforms.telegram.adapter:_build_adapter",
        build_adapter
    ),
    code!(
        "plugins.platforms.telegram.adapter:_apply_yaml_config",
        apply_yaml_config
    ),
];
