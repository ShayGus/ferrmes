//! `plugins.platforms.buzz.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.buzz.adapter:_reply_to_mode`
fn reply_to_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let extra = locals.take("extra");
        let mode_env = if world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.buzz.adapter:_profile_scoped",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "plugins.platforms.buzz.adapter:_get_scoped_secret",
                Args::new([text("BUZZ_REPLY_TO_MODE")]),
            )
            .await?
        } else {
            call(world, "os:getenv", Args::new([text("BUZZ_REPLY_TO_MODE")])).await?
        };
        let mode = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = mode_env.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    {
                                        let first_1 = call(
                                            world,
                                            "builtins:getattr",
                                            Args::new([
                                                config.clone(),
                                                text("reply_to_mode"),
                                                text("first"),
                                            ]),
                                        )
                                        .await?;
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("first")
                                        }
                                    }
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
        let rit = call(
            world,
            "plugins.platforms.buzz.adapter:_setting_or",
            Args::new([
                text("BUZZ_REPLY_IN_THREAD"),
                extra.clone(),
                text("reply_in_thread"),
                Val::None,
            ]),
        )
        .await?;
        Ok(
            if !rit.is_none()
                && (contains(
                    world,
                    &Val::tuple([text("false"), text("0"), text("no"), text("off")]),
                    &world
                        .call(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([rit.clone()])).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                text("off")
            } else {
                mode.clone()
            },
        )
    })
}

/// `plugins.platforms.buzz.adapter:_standalone_send`
fn standalone_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pconfig = locals.take("pconfig");
        let chat_id = locals.take("chat_id");
        let message = locals.take("message");
        let thread_id = locals.take("thread_id");
        let media_files = locals.take("media_files");
        let extra = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([pconfig.clone(), text("extra"), NewDict::default().done()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let relay = call(
            world,
            "plugins.platforms.buzz.adapter:_configured_relay",
            Args::new([extra.clone()]),
        )
        .await?;
        let private_key = call(
            world,
            "plugins.platforms.buzz.adapter:_resolve_private_key",
            Args::new([extra.clone()]),
        )
        .await?;
        let mut auth_tag = Val::None;
        let mut done_2 = block(async {
            auth_tag = call(
                world,
                "plugins.platforms.buzz.adapter:_resolve_auth_tag",
                Args::new([extra.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "plugins.platforms.buzz.adapter:send_error",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("Buzz standalone send: ");
                                shown_4 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_4)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let cli_path = call(
            world,
            "plugins.platforms.buzz.adapter:_configured_cli_path",
            Args::new([extra.clone()]),
        )
        .await?;
        if !world.is_true(&relay).await? || !world.is_true(&private_key).await? {
            return call(
                world,
                "plugins.platforms.buzz.adapter:send_error",
                Args::new([text(
                    "Buzz standalone send: BUZZ_RELAY_URL and BUZZ_PRIVATE_KEY must be configured",
                )]),
            )
            .await;
        }
        if !world.is_true(&cli_path).await? {
            return call(
                world,
                "plugins.platforms.buzz.adapter:send_error",
                Args::new([text("Buzz standalone send: buzz CLI binary not found")]),
            )
            .await;
        }
        let mut target = Val::None;
        if !(world
            .is_true(&{
                target = {
                    let first_5 = world
                        .call(
                            &{
                                let first_6 = chat_id.clone();
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        call(
                            world,
                            "plugins.platforms.buzz.adapter:_configured_home_channel",
                            Args::new([extra.clone()]),
                        )
                        .await?
                    }
                };
                target.clone()
            })
            .await?)
        {
            return call(
                world,
                "plugins.platforms.buzz.adapter:send_error",
                Args::new([text(
                    "Buzz standalone send: no target channel (set BUZZ_HOME_CHANNEL)",
                )]),
            )
            .await;
        }
        let mut args_ = list(vec![
            text("messages"),
            text("send"),
            text("--channel"),
            target.clone(),
            text("--content"),
            text("-"),
        ]);
        if world.is_true(&thread_id).await?
            && (!equal(
                world,
                &call(
                    world,
                    "plugins.platforms.buzz.adapter:_reply_to_mode",
                    Args::new([pconfig.clone(), extra.clone()]),
                )
                .await?,
                &text("off"),
            )
            .await?)
        {
            args_ = change(
                world,
                Op::Add,
                &args_,
                &list(vec![
                    text("--reply-to"),
                    call(world, "builtins:str", Args::new([thread_id.clone()])).await?,
                ]),
            )
            .await?;
        }
        let mut each_7 = Each::of(world, &{
            let first_9 = media_files.clone();
            if world.is_true(&first_9).await? {
                first_9
            } else {
                list(vec![])
            }
        })
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let media = thing_8;
            args_ = change(
                world,
                Op::Add,
                &args_,
                &list(vec![
                    text("--file"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([
                            if world
                                .is_instance(
                                    &media,
                                    &Val::tuple([
                                        world.name("builtins:list")?,
                                        world.name("builtins:tuple")?,
                                    ]),
                                )
                                .await?
                                && world.is_true(&media).await?
                            {
                                item(world, &media, &Val::Int(0)).await?
                            } else {
                                media.clone()
                            },
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        let mut code_ = Val::None;
        let mut out = Val::None;
        let mut err = Val::None;
        let mut done_10 = block(async {
let [part_11, part_12, part_13] = unpack(world, &world.wait(call(world, "plugins.platforms.buzz.adapter:_exec_buzz", Args::new([cli_path.clone(), args_.clone()]).with("relay_url", relay.clone()).with("private_key", private_key.clone()).with("auth_tag", auth_tag.clone()).with("input_text", message.clone())).await?).await?).await?;
code_ = part_11;
out = part_12;
err = part_13;
let escaped = if !equal(world, &code_, &Val::Int(0)).await? { call(world, "plugins.platforms.buzz.adapter:_escape_unresolved_presentation_mention", Args::new([message.clone(), err.clone()])).await? } else { Val::None };
if !escaped.is_none() {
world.call(&world.look_up("plugins.platforms.buzz.adapter:logger").await?, "info", Args::new([text("Buzz: retrying standalone message after unresolved presentation-mention preflight")])).await?;
let [part_14, part_15, part_16] = unpack(world, &world.wait(call(world, "plugins.platforms.buzz.adapter:_exec_buzz", Args::new([cli_path.clone(), args_.clone()]).with("relay_url", relay.clone()).with("private_key", private_key.clone()).with("input_text", escaped.clone())).await?).await?).await?;
code_ = part_14;
out = part_15;
err = part_16;
}
Ok(Flow::Next)
}).await;
        if let Err(error_17) = &done_10 {
            let error_17 = error_17.clone();
            if takes(
                world,
                &error_17,
                &world.look_up("asyncio:CancelledError").await?,
            )
            .await?
            {
                done_10 = block(async {
                    return Err(error_17.clone());
                })
                .await;
            } else if takes(world, &error_17, &world.name("builtins:OSError")?).await? {
                let e = Val::from(error_17.clone());
                done_10 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "plugins.platforms.buzz.adapter:send_error",
                            Args::new([{
                                let mut shown_18 = String::new();
                                shown_18.push_str("Buzz standalone send failed to launch CLI: ");
                                shown_18 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "plugins.platforms.buzz.adapter:_bounded_cli_message",
                                        Args::new([call(
                                            world,
                                            "builtins:str",
                                            Args::new([e.clone()]),
                                        )
                                        .await?]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_18)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !equal(world, &code_, &Val::Int(0)).await? {
            return call(
                world,
                "plugins.platforms.buzz.adapter:send_error",
                Args::new([{
                    let mut shown_19 = String::new();
                    shown_19.push_str("Buzz standalone send failed: ");
                    shown_19 += &shown(
                        world,
                        &call(
                            world,
                            "plugins.platforms.buzz.adapter:_cli_error_message",
                            Args::new([err.clone(), code_.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_19)
                }]),
            )
            .await;
        }
        let [part_20, part_21] = unpack(
            world,
            &call(
                world,
                "plugins.platforms.buzz.adapter:_parse_send_receipt",
                Args::new([out.clone()]),
            )
            .await?,
        )
        .await?;
        let event_id = part_20;
        let receipt_error = part_21;
        if world.is_true(&receipt_error).await? {
            return call(
                world,
                "plugins.platforms.buzz.adapter:send_error",
                Args::new([{
                    let mut shown_22 = String::new();
                    shown_22.push_str("Buzz standalone send failed: ");
                    shown_22 += &shown(world, &receipt_error, ' ', "").await?;
                    Val::from(shown_22)
                }]),
            )
            .await;
        }
        let result = {
            let new_23 = NewDict::default();
            new_23.put(text("success"), Val::Bool(true));
            new_23.put(text("message_id"), event_id.clone());
            new_23.done()
        };
        if world.is_true(&media_files).await? {
            put_item(world, &result, &text("media_delivered"), Val::Bool(true)).await?;
        }
        Ok(result.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.buzz.adapter:_reply_to_mode",
        reply_to_mode
    ),
    code!(
        "plugins.platforms.buzz.adapter:_standalone_send",
        standalone_send
    ),
];
