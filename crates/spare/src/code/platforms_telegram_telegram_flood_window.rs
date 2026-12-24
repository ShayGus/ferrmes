//! `plugins.platforms.telegram.telegram_flood_window` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_flood_window:send_draft`
fn send_draft(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let draft_id = locals.take("draft_id");
        let content = locals.take("content");
        let metadata = locals.take("metadata");
        let text_send_deadline = world
            .look_up("plugins.platforms.telegram.adapter:_TEXT_SEND_DEADLINE")
            .await?;
        let await_with_thread_deadline = world
            .look_up("plugins.platforms.telegram.adapter:_await_with_thread_deadline")
            .await?;
        let redact_telegram_error_text = world
            .look_up("plugins.platforms.telegram.adapter:_redact_telegram_error_text")
            .await?;
        let normalize_telegram_chat_id = world
            .look_up("plugins.platforms.telegram.adapter:normalize_telegram_chat_id")
            .await?;
        let utf16_len = world
            .look_up("plugins.platforms.telegram.adapter:utf16_len")
            .await?;
        if !(world.is_true(&world.get(&adapter, "_bot").await?).await?) {
            return call(
                world,
                "plugins.platforms.telegram.telegram_flood_window:SendResult",
                Args::default()
                    .with("success", Val::Bool(false))
                    .with("error", text("not_connected")),
            )
            .await;
        }
        let parsemode = world.look_up("telegram.constants:ParseMode").await?;
        let mut skipped = Val::None;
        if !{
            skipped = call(
                world,
                "plugins.platforms.telegram.telegram_flood_window:skipped_draft",
                Args::new([adapter.clone(), chat_id.clone()]),
            )
            .await?;
            skipped.clone()
        }
        .is_none()
        {
            return Ok(skipped.clone());
        }
        let plain_drafts = Val::Bool(matches!(
            call(
                world,
                "builtins:getattr",
                Args::new([
                    adapter.clone(),
                    text("DRAFT_STREAM_PREFIX_STABLE"),
                    Val::Bool(false)
                ])
            )
            .await?,
            Val::Bool(true)
        ));
        let mut over = Val::None;
        if !world.is_true(&plain_drafts).await?
            && world
                .is_true(
                    &world
                        .call(
                            &adapter,
                            "_should_attempt_rich_draft",
                            Args::new([content.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            if !{
                over = call(
                    world,
                    "plugins.platforms.telegram.telegram_flood_window:_over_budget",
                    Args::new([adapter.clone(), chat_id.clone()]),
                )
                .await?;
                over.clone()
            }
            .is_none()
            {
                return Ok(over.clone());
            }
            if world
                .is_true(
                    &world
                        .wait(
                            world
                                .call(
                                    &adapter,
                                    "_try_send_rich_draft",
                                    Args::new([
                                        chat_id.clone(),
                                        draft_id.clone(),
                                        content.clone(),
                                        metadata.clone(),
                                    ]),
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?
            {
                return call(
                    world,
                    "plugins.platforms.telegram.telegram_flood_window:SendResult",
                    Args::default()
                        .with("success", Val::Bool(true))
                        .with("message_id", Val::None),
                )
                .await;
            }
        }
        if !{
            skipped = call(
                world,
                "plugins.platforms.telegram.telegram_flood_window:skipped_draft",
                Args::new([adapter.clone(), chat_id.clone()]),
            )
            .await?;
            skipped.clone()
        }
        .is_none()
        {
            return Ok(skipped.clone());
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        world.get(&adapter, "_bot").await?,
                        text("send_message_draft"),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "plugins.platforms.telegram.telegram_flood_window:SendResult",
                Args::default()
                    .with("success", Val::Bool(false))
                    .with("error", text("api_unavailable")),
            )
            .await;
        }
        let mut text_ = Val::None;
        if ordered(
            world,
            &world
                .call(&utf16_len, "__call__", Args::new([content.clone()]))
                .await?,
            &world.get(&adapter, "MAX_MESSAGE_LENGTH").await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            text_ = content.clone();
        } else if world.is_true(&plain_drafts).await? {
            text_ = call(
                world,
                "plugins.platforms.telegram.telegram_flood_window:fit_prefix",
                Args::new([
                    content.clone(),
                    world.get(&adapter, "MAX_MESSAGE_LENGTH").await?,
                    utf16_len.clone(),
                ])
                .with("suffix", text("")),
            )
            .await?;
        } else {
            text_ = item(
                world,
                &world
                    .call(
                        &adapter,
                        "truncate_message",
                        Args::new([
                            content.clone(),
                            world.get(&adapter, "MAX_MESSAGE_LENGTH").await?,
                        ])
                        .with("len_fn", utf16_len.clone()),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
        }
        let plain_rich_preview = call(
            world,
            "builtins:bool",
            Args::new([{
                let first_2 = call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        adapter.clone(),
                        text("_rich_messages_enabled"),
                        Val::Bool(false),
                    ]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    {
                        let first_1 = Val::Bool(
                            !(world
                                .is_true(
                                    &call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            adapter.clone(),
                                            text("_rich_drafts_enabled"),
                                            Val::Bool(false),
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?),
                        );
                        if world.is_true(&first_1).await? {
                            world
                                .call(
                                    &adapter,
                                    "_needs_rich_rendering",
                                    Args::new([text_.clone()]),
                                )
                                .await?
                        } else {
                            first_1
                        }
                    }
                } else {
                    first_2
                }
            }]),
        )
        .await?;
        let draft_thread_kwargs = world
            .call(
                &adapter,
                "_thread_kwargs_for_draft",
                Args::new([chat_id.clone(), metadata.clone()]),
            )
            .await?;
        let plain_preview = {
            let first_3 = plain_rich_preview.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                plain_drafts.clone()
            }
        };
        let mut e = Val::None;
        let mut each_4 = Each::of(
            world,
            &if world.is_true(&plain_preview).await? {
                Val::tuple([Val::Bool(false)])
            } else {
                Val::tuple([Val::Bool(true), Val::Bool(false)])
            },
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let use_markdown = thing_5;
            let kwargs = {
                let new_6 = NewDict::default();
                new_6.put(
                    text("chat_id"),
                    world
                        .call(
                            &normalize_telegram_chat_id,
                            "__call__",
                            Args::new([chat_id.clone()]),
                        )
                        .await?,
                );
                new_6.put(
                    text("draft_id"),
                    call(world, "builtins:int", Args::new([draft_id.clone()])).await?,
                );
                new_6.put(
                    text("text"),
                    if world.is_true(&use_markdown).await? {
                        world
                            .call(&adapter, "format_message", Args::new([text_.clone()]))
                            .await?
                    } else {
                        text_.clone()
                    },
                );
                new_6.done()
            };
            if world.is_true(&use_markdown).await? {
                put_item(
                    world,
                    &kwargs,
                    &text("parse_mode"),
                    world.get(&parsemode, "MARKDOWN_V2").await?,
                )
                .await?;
            }
            world
                .call(&kwargs, "update", Args::new([draft_thread_kwargs.clone()]))
                .await?;
            if !{
                over = call(
                    world,
                    "plugins.platforms.telegram.telegram_flood_window:_over_budget",
                    Args::new([adapter.clone(), chat_id.clone()]),
                )
                .await?;
                over.clone()
            }
            .is_none()
            {
                return Ok(over.clone());
            }
            let mut done_7 = block(async {
                if world
                    .is_true(
                        &world
                            .wait(
                                world
                                    .call(
                                        &await_with_thread_deadline,
                                        "__call__",
                                        Args::new([world
                                            .call(
                                                &world.get(&adapter, "_bot").await?,
                                                "send_message_draft",
                                                Args::default().all_named(&kwargs, world).await?,
                                            )
                                            .await?])
                                        .with("timeout", text_send_deadline.clone())
                                        .with("label", text("telegram-send"))
                                        .with("dump_on_blocked_loop", Val::Bool(false)),
                                    )
                                    .await?,
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "plugins.platforms.telegram.telegram_flood_window:SendResult",
                            Args::default()
                                .with("success", Val::Bool(true))
                                .with("message_id", Val::None),
                        )
                        .await?,
                    ));
                }
                return Ok(Flow::Return(
                    call(
                        world,
                        "plugins.platforms.telegram.telegram_flood_window:SendResult",
                        Args::default()
                            .with("success", Val::Bool(false))
                            .with("error", text("draft_rejected")),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_8) = &done_7 {
                let error_8 = error_8.clone();
                if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                    e = Val::from(error_8.clone());
                    done_7 = block(async {
if world.is_true(&use_markdown).await? && world.is_true(&world.call(&adapter, "_is_bad_request_error", Args::new([e.clone()])).await?).await? {
world.call(&world.look_up("plugins.platforms.telegram.telegram_flood_window:logger").await?, "debug", Args::new([text("[%s] sendMessageDraft MarkdownV2 rejected, retrying as plain text (chat=%s draft_id=%s): %s"), world.get(&adapter, "name").await?, chat_id.clone(), draft_id.clone(), world.call(&redact_telegram_error_text, "__call__", Args::new([e.clone()])).await?])).await?;
return Ok(Flow::Continue);
}
world.call(&world.look_up("plugins.platforms.telegram.telegram_flood_window:logger").await?, "debug", Args::new([text("[%s] sendMessageDraft failed (chat=%s draft_id=%s): %s"), world.get(&adapter, "name").await?, chat_id.clone(), draft_id.clone(), e.clone()])).await?;
if world.is_true(&call(world, "plugins.platforms.telegram.telegram_flood_window:note_flood", Args::new([adapter.clone(), chat_id.clone(), e.clone()])).await?).await? {
return Ok(Flow::Return({ let first_9 = call(world, "plugins.platforms.telegram.telegram_flood_window:skipped_draft", Args::new([adapter.clone(), chat_id.clone()])).await?;
if world.is_true(&first_9).await? { first_9 } else { call(world, "plugins.platforms.telegram.telegram_flood_window:SendResult", Args::default().with("success", Val::Bool(false)).with("error", world.call(&redact_telegram_error_text, "__call__", Args::new([e.clone()])).await?)).await? } }));
}
return Ok(Flow::Return(call(world, "plugins.platforms.telegram.telegram_flood_window:SendResult", Args::default().with("success", Val::Bool(false)).with("error", world.call(&redact_telegram_error_text, "__call__", Args::new([e.clone()])).await?)).await?));
}).await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        call(
            world,
            "plugins.platforms.telegram.telegram_flood_window:SendResult",
            Args::default()
                .with("success", Val::Bool(false))
                .with("error", text("draft_rejected")),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_flood_window:send_draft",
    send_draft
)];
