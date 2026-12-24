//! `plugins.platforms.telegram.telegram_vault_code` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt`
fn telegram_vault_code_mixin_send_vault_code_prompt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let chat_id = locals.shared("chat_id");
        let site = locals.take("site");
        let hint = locals.take("hint");
        let user_id = locals.take("user_id");
        let submit = locals.take("submit");
        let timeout_s = locals.take("timeout_s");
        let metadata = locals.take("metadata");
        let forcereply = world.look_up("telegram:ForceReply").await?;
        let parsemode = world.look_up("telegram.constants:ParseMode").await?;
        let html = world.look_up("html").await?;
        let text_ = Shared::of(
            op(
                world,
                Op::Add,
                &{
                    let mut shown_1 = String::new();
                    shown_1.push_str("<b>");
                    shown_1 += &shown(
                        world,
                        &world
                            .call(
                                &html,
                                "escape",
                                Args::new([call(
                                    world,
                                    "plugins.platforms.telegram.telegram_vault_code:_t",
                                    Args::new([text("platform.shared.vault_code.title")])
                                        .with("site", site.clone()),
                                )
                                .await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("</b>\n");
                    Val::from(shown_1)
                },
                &world
                    .call(
                        &html,
                        "escape",
                        Args::new([call(
                            world,
                            "plugins.platforms.telegram.telegram_vault_code:_t",
                            Args::new([text("platform.telegram.vault_code.body")])
                                .with("site", site.clone()),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?,
        );
        if world.is_true(&hint).await? {
            text_.set(change(world, Op::Add, &text_.get(), &op(world, Op::Add, &text("\n"), &world.call(&html, "escape", Args::new([item(world, &hint, &slice(world, Val::None, world.look_up("plugins.platforms.telegram.telegram_vault_code:_HINT_LIMIT").await?, Val::None).await?).await?])).await?).await?).await?);
        }
        if world
            .is_true(
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([chat_id.get()])).await?,
                        "startswith",
                        Args::new([text("-")]),
                    )
                    .await?,
            )
            .await?
        {
            text_.set(
                op(
                    world,
                    Op::Add,
                    &{
                        let mut shown_2 = String::new();
                        shown_2.push_str("<a href=\"tg://user?id=");
                        shown_2 += &shown(
                            world,
                            &call(world, "builtins:int", Args::new([user_id.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str("\">\u{2063}</a>");
                        Val::from(shown_2)
                    },
                    &text_.get(),
                )
                .await?,
            );
        }
        let reply_markup = Shared::of(world.call(&forcereply, "__call__", Args::default().with("selective", Val::Bool(true)).with("input_field_placeholder", item(world, &call(world, "plugins.platforms.telegram.telegram_vault_code:_t", Args::new([text("platform.shared.vault_code.input_label")])).await?, &slice(world, Val::None, world.look_up("plugins.platforms.telegram.telegram_vault_code:_PLACEHOLDER_LIMIT").await?, Val::None).await?).await?)).await?);
        let pending = Shared::of(NewDict::default().done());
        let build = world.closure("plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt.<locals>.build", &[], telegram_vault_code_mixin_send_vault_code_prompt_build, vec![], &[("chat_id", &chat_id), ("pending", &pending), ("reply_markup", &reply_markup), ("text", &text_)]);
        let result = world
            .wait(
                world
                    .call(
                        &this.get(),
                        "_send_prompt",
                        Args::new([
                            text("send_vault_code_prompt"),
                            chat_id.get(),
                            metadata.clone(),
                            build.clone(),
                        ])
                        .with("parse_mode", world.get(&parsemode, "HTML").await?)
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
            .await?;
        if world.is_true(&world.get(&result, "success").await?).await?
            && world.is_true(&pending.get()).await?
        {
            let key = Shared::of(Val::tuple([
                item(world, &pending.get(), &text("chat_id")).await?,
                item(world, &pending.get(), &text("message_id")).await?,
            ]));
            let new_3 = call(
                world,
                "plugins.platforms.telegram.telegram_vault_code:_CodeReply",
                Args::default()
                    .with("submit", submit.clone())
                    .with(
                        "user_id",
                        call(world, "builtins:str", Args::new([user_id.clone()])).await?,
                    )
                    .with(
                        "chat_id",
                        item(world, &pending.get(), &text("chat_id")).await?,
                    )
                    .with(
                        "prompt_message_id",
                        item(world, &pending.get(), &text("message_id")).await?,
                    )
                    .with("prompt_text", text_.get())
                    .with(
                        "expires_at",
                        op(
                            world,
                            Op::Add,
                            &call(world, "time:monotonic", Args::default()).await?,
                            &timeout_s,
                        )
                        .await?,
                    ),
            )
            .await?;
            put_item(
                world,
                &world
                    .call(&this.get(), "_vault_code_replies", Args::default())
                    .await?,
                &key.get(),
                new_3,
            )
            .await?;
            let own_4 = world
                .look_up("plugins.platforms.telegram.telegram_vault_code:_DropPendingCodeUpdates")
                .await?;
            let new = change(
                world,
                Op::Add,
                &world.get(&own_4, "pending").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_4, "pending", new).await?;
            world.call(&call(world, "asyncio:get_running_loop", Args::default()).await?, "call_later", Args::new([timeout_s.clone(), world.closure("plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt.<locals>.<lambda>", &[], telegram_vault_code_mixin_send_vault_code_prompt_lambda, vec![], &[("key", &key), ("self", &this)])])).await?;
        }
        Ok(result.clone())
    })
}

/// `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt.<locals>.build`
fn telegram_vault_code_mixin_send_vault_code_prompt_build(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chat_id = locals.shared("chat_id");
        let pending = locals.shared("pending");
        let reply_markup = locals.shared("reply_markup");
        let text_ = locals.shared("text");
        let remember = world.closure("plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt.<locals>.build.<locals>.remember", &[], telegram_vault_code_mixin_send_vault_code_prompt_build_remember, vec![Param { name: "msg", kind: "", default: None }], &[("chat_id", &chat_id), ("pending", &pending)]);
        Ok(Val::tuple([
            text_.get(),
            reply_markup.get(),
            remember.clone(),
        ]))
    })
}

/// `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt.<locals>.build.<locals>.remember`
fn telegram_vault_code_mixin_send_vault_code_prompt_build_remember(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let chat_id = locals.shared("chat_id");
        let pending = locals.shared("pending");
        let new_1 = call(
            world,
            "builtins:str",
            Args::new([world.get(&msg, "message_id").await?]),
        )
        .await?;
        put_item(world, &pending.get(), &text("message_id"), new_1).await?;
        let new_2 = call(
            world,
            "builtins:str",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([msg.clone(), text("chat_id"), chat_id.get()]),
            )
            .await?]),
        )
        .await?;
        put_item(world, &pending.get(), &text("chat_id"), new_2).await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt.<locals>.<lambda>`
fn telegram_vault_code_mixin_send_vault_code_prompt_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.shared("key");
        let this = locals.shared("self");
        Ok(call(
            world,
            "asyncio:ensure_future",
            Args::new([world
                .call(
                    &this.get(),
                    "_retire_vault_code_reply",
                    Args::new([key.get(), text("ended")]),
                )
                .await?]),
        )
        .await?)
    })
}

/// `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._retire_vault_code_reply`
fn telegram_vault_code_mixin_retire_vault_code_reply(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let outcome = locals.take("outcome");
        let reply = world
            .call(&this, "_pop_vault_code_reply", Args::new([key.clone()]))
            .await?;
        if !reply.is_none() {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_mark_vault_code_card",
                            Args::new([reply.clone(), outcome.clone()]),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._match_vault_code_card`
fn telegram_vault_code_mixin_match_vault_code_card(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let chat_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([msg.clone(), text("chat_id"), text("")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let user_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([msg.clone(), text("from_user"), Val::None]),
                        )
                        .await?,
                        text("id"),
                        text(""),
                    ]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let replied_to = call(
            world,
            "builtins:getattr",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([msg.clone(), text("reply_to_message"), Val::None]),
                )
                .await?,
                text("message_id"),
                Val::None,
            ]),
        )
        .await?;
        let now = call(world, "time:monotonic", Args::default()).await?;
        if !replied_to.is_none() {
            let key = Val::tuple([
                chat_id.clone(),
                call(world, "builtins:str", Args::new([replied_to.clone()])).await?,
            ]);
            let reply = world
                .call(
                    &world
                        .call(&this, "_vault_code_replies", Args::default())
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !reply.is_none()
                && (equal(world, &world.get(&reply, "user_id").await?, &user_id).await?)
            {
                return Ok(Val::tuple([
                    if ordered(
                        world,
                        &now,
                        &world.get(&reply, "expires_at").await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?
                    {
                        key.clone()
                    } else {
                        Val::None
                    },
                    Val::Bool(
                        ordered(
                            world,
                            &now,
                            &world.get(&reply, "expires_at").await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?,
                    ),
                ]));
            }
            if equal(
                world,
                &world
                    .call(
                        &world
                            .call(&this, "_retired_vault_code_cards", Args::default())
                            .await?,
                        "get",
                        Args::new([key.clone()]),
                    )
                    .await?,
                &user_id,
            )
            .await?
            {
                return Ok(Val::tuple([Val::None, Val::Bool(true)]));
            }
        }
        if !equal(
            world,
            &call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([msg.clone(), text("chat"), Val::None]),
                        )
                        .await?,
                        text("type"),
                        text(""),
                    ]),
                )
                .await?]),
            )
            .await?,
            &text("private"),
        )
        .await?
        {
            return Ok(Val::tuple([Val::None, Val::Bool(false)]));
        }
        let live = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(&this, "_vault_code_replies", Args::default())
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let k = part_6;
                let r = part_7;
                if !((equal(world, &item(world, &k, &Val::Int(0)).await?, &chat_id).await?)
                    && (equal(world, &world.get(&r, "user_id").await?, &user_id).await?)
                    && (ordered(
                        world,
                        &now,
                        &world.get(&r, "expires_at").await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?))
                {
                    continue;
                }
                all_3.push(k.clone());
            }
            all_3
        });
        Ok(Val::tuple([
            if world.is_true(&live).await? {
                item(world, &live, &Val::Int(-1)).await?
            } else {
                Val::None
            },
            Val::Bool(false),
        ]))
    })
}

/// `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.consume_vault_code_reply`
fn telegram_vault_code_mixin_consume_vault_code_reply(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(&this, "_match_vault_code_card", Args::new([msg.clone()]))
                .await?,
        )
        .await?;
        let key = part_1;
        let to_ended_card = part_2;
        let reply = if !key.is_none() {
            world
                .call(&this, "_pop_vault_code_reply", Args::new([key.clone()]))
                .await?
        } else {
            Val::None
        };
        if reply.is_none() && !world.is_true(&to_ended_card).await? {
            return Ok(Val::Bool(false));
        }
        world.call(&this, "_accept_update", Args::default()).await?;
        let chat_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_3 = call(
                    world,
                    "builtins:getattr",
                    Args::new([msg.clone(), text("chat_id"), text("")]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let mut code_ = world
            .call(
                &{
                    let first_4 = call(
                        world,
                        "builtins:getattr",
                        Args::new([msg.clone(), text("text"), text("")]),
                    )
                    .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let deleted = world
            .wait(
                world
                    .call(
                        &this,
                        "delete_message_confirmed",
                        Args::new([
                            chat_id.clone(),
                            call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&msg, "message_id").await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
        let accepted = {
            let first_6 = Val::Bool(!reply.is_none());
            if world.is_true(&first_6).await? {
                {
                    let first_5 = call(world, "builtins:bool", Args::new([code_.clone()])).await?;
                    if world.is_true(&first_5).await? {
                        world
                            .call(&reply, "submit", Args::new([code_.clone()]))
                            .await?
                    } else {
                        first_5
                    }
                }
            } else {
                first_6
            }
        };
        code_ = text("");
        if !reply.is_none() {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_mark_vault_code_card",
                            Args::new([
                                reply.clone(),
                                if world.is_true(&accepted).await? {
                                    text("submitted")
                                } else {
                                    text("ended")
                                },
                            ]),
                        )
                        .await?,
                )
                .await?;
        }
        let notice_card = {
            let first_7 = reply.clone();
            if world.is_true(&first_7).await? {
                first_7
            } else {
                call(world, "plugins.platforms.telegram.telegram_vault_code:_CodeReply", Args::default().with("submit", world.closure("plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.consume_vault_code_reply.<locals>.<lambda>", &[], telegram_vault_code_mixin_consume_vault_code_reply_lambda, vec![Param { name: "_c", kind: "", default: None }], &[])).with("user_id", text("")).with("chat_id", chat_id.clone()).with("prompt_message_id", call(world, "builtins:str", Args::new([world.get(&msg, "reply_to_message.message_id").await?])).await?).with("prompt_text", text("")).with("expires_at", Val::Float(0.0))).await?
            }
        };
        if !world.is_true(&deleted).await? {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_vault_code_notice",
                            Args::new([
                                notice_card.clone(),
                                text("platform.telegram.vault_code.delete_failed"),
                            ]),
                        )
                        .await?,
                )
                .await?;
        }
        if !world.is_true(&accepted).await? {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_vault_code_notice",
                            Args::new([
                                notice_card.clone(),
                                text("platform.shared.vault_code.ended"),
                            ]),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.consume_vault_code_reply.<locals>.<lambda>`
fn telegram_vault_code_mixin_consume_vault_code_reply_lambda(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.send_vault_code_prompt",
        telegram_vault_code_mixin_send_vault_code_prompt
    ),
    code!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._retire_vault_code_reply",
        telegram_vault_code_mixin_retire_vault_code_reply
    ),
    code!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin._match_vault_code_card",
        telegram_vault_code_mixin_match_vault_code_card
    ),
    code!(
        "plugins.platforms.telegram.telegram_vault_code:TelegramVaultCodeMixin.consume_vault_code_reply",
        telegram_vault_code_mixin_consume_vault_code_reply
    ),
];
