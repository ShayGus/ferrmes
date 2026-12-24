//! `plugins.platforms.telegram.standalone` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.standalone:_telegram_bot`
fn telegram_bot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let mut extra = locals.take("extra");
        let bot = world.look_up("telegram:Bot").await?;
        let describe_proxy_error = world
            .look_up("gateway.platforms.base:describe_proxy_error")
            .await?;
        let resolve_proxy_url = world
            .look_up("gateway.platforms.base:resolve_proxy_url")
            .await?;
        let safe_proxy_url_for_log = world
            .look_up("gateway.platforms.base:safe_proxy_url_for_log")
            .await?;
        let mut proxy = Val::None;
        extra = {
            let first_1 = extra.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let bot_api_urls = world
            .look_up("plugins.platforms.telegram.telegram_network:bot_api_urls")
            .await?;
        let base_url = world
            .call(&extra, "get", Args::new([text("base_url")]))
            .await?;
        let urls = world
            .call(&bot_api_urls, "__call__", Args::new([extra.clone()]))
            .await?;
        let mut done_2 = block(async {
            let httpxrequest = world.look_up("telegram.request:HTTPXRequest").await?;
            let build_ptb_requests = world
                .look_up("plugins.platforms.telegram.telegram_network:build_ptb_requests")
                .await?;
            let proxy_target_hosts = world
                .look_up("plugins.platforms.telegram.telegram_network:proxy_target_hosts")
                .await?;
            let telegram_verify = world
                .look_up("plugins.platforms.telegram.telegram_network:telegram_verify")
                .await?;
            let fallback_ips = if world.is_true(&base_url).await? {
                list(vec![])
            } else {
                call(
                    world,
                    "plugins.platforms.telegram.standalone:_telegram_fallback_ips",
                    Args::new([extra.clone()]),
                )
                .await?
            };
            proxy = world
                .call(
                    &resolve_proxy_url,
                    "__call__",
                    Args::new([text("TELEGRAM_PROXY")])
                        .with(
                            "target_hosts",
                            world
                                .call(
                                    &proxy_target_hosts,
                                    "__call__",
                                    Args::new([base_url.clone(), fallback_ips.clone()]),
                                )
                                .await?,
                        )
                        .with(
                            "configured",
                            world
                                .call(&extra, "get", Args::new([text("proxy_url")]))
                                .await?,
                        ),
                )
                .await?;
            if world.is_true(&proxy).await? {
                world
                    .call(
                        &world
                            .look_up("plugins.platforms.telegram.standalone:logger")
                            .await?,
                        "info",
                        Args::new([
                            text("send_message: standalone Telegram send routed through proxy %s"),
                            world
                                .call(
                                    &safe_proxy_url_for_log,
                                    "__call__",
                                    Args::new([proxy.clone()]),
                                )
                                .await?,
                        ]),
                    )
                    .await?;
            }
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(
                        &build_ptb_requests,
                        "__call__",
                        Args::new([httpxrequest.clone()])
                            .with("fallback_ips", fallback_ips.clone())
                            .with("proxy_url", proxy.clone())
                            .with(
                                "verify",
                                world
                                    .call(
                                        &telegram_verify,
                                        "__call__",
                                        Args::new([extra.clone(), Val::None]),
                                    )
                                    .await?,
                            ),
                    )
                    .await?,
            )
            .await?;
            let request = part_3;
            let updates_request = part_4;
            return Ok(Flow::Return(
                world
                    .call(
                        &bot,
                        "__call__",
                        Args::default()
                            .with("token", token.clone())
                            .with("request", request.clone())
                            .with("get_updates_request", updates_request.clone())
                            .all_named(&urls, world)
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_2 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let request_err = Val::from(error_5.clone());
                done_2 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.standalone:logger").await?, "warning", Args::new([text("send_message: failed to build the Telegram request (%s), using PTB defaults"), { let first_6 = world.call(&describe_proxy_error, "__call__", Args::new([request_err.clone(), proxy.clone()])).await?;
if world.is_true(&first_6).await? { first_6 } else { call(world, "plugins.platforms.telegram.standalone:_sanitize_error_text", Args::new([request_err.clone()])).await? } }]).with("exc_info", Val::Bool(world.call(&describe_proxy_error, "__call__", Args::new([request_err.clone(), proxy.clone()])).await?.is_none()))).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &bot,
                "__call__",
                Args::default()
                    .with("token", token.clone())
                    .all_named(&urls, world)
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.standalone:_telegram_send_one_media`
fn telegram_send_one_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bot = locals.shared("bot");
        let chat_id = locals.shared("chat_id");
        let media_path = locals.take("media_path");
        let is_voice = locals.shared("is_voice");
        let caption = locals.take("caption");
        let parse_mode = locals.take("parse_mode");
        let has_html = locals.take("has_html");
        let thread_kwargs = locals.take("thread_kwargs");
        let force_document = locals.shared("force_document");
        let ext = Shared::of(
            world
                .call(
                    &item(
                        world,
                        &call(world, "posixpath:splitext", Args::new([media_path.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        );
        let voice_note = {
            let first_1 = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("plugins.platforms.telegram.standalone:_VOICE_EXTS")
                        .await?,
                    &ext.get(),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                is_voice.get()
            } else {
                first_1
            }
        };
        let media_kwargs = Shared::of({
            let new_2 = NewDict::default();
            new_2.all(&thread_kwargs, world).await?;
            new_2
                .all(
                    &if !caption.is_none() && !world.is_true(&voice_note).await? {
                        {
                            let new_3 = NewDict::default();
                            new_3.put(text("caption"), caption.clone());
                            new_3.put(text("parse_mode"), parse_mode.clone());
                            new_3.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_2.done()
        });
        if world.is_true(&voice_note).await?
            || (contains(
                world,
                &world
                    .look_up("plugins.platforms.telegram.standalone:_TELEGRAM_SEND_AUDIO_EXTS")
                    .await?,
                &ext.get(),
            )
            .await?)
        {
            let scope_4 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                let probe_voice_duration_seconds = world
                    .look_up("plugins.platforms.telegram.adapter:_probe_voice_duration_seconds")
                    .await?;
                let duration = world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([probe_voice_duration_seconds.clone(), media_path.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                if !duration.is_none() {
                    let new_6 = duration.clone();
                    put_item(world, &media_kwargs.get(), &text("duration"), new_6).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut thumb_path = Val::None;
        if contains(
            world,
            &world
                .look_up("plugins.platforms.telegram.standalone:_VIDEO_EXTS")
                .await?,
            &ext.get(),
        )
        .await?
        {
            let scope_7 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                let probe_video_geometry = world
                    .look_up("plugins.platforms.telegram.adapter:_probe_video_geometry")
                    .await?;
                let video_thumbnail_jpeg = world
                    .look_up("plugins.platforms.telegram.adapter:_video_thumbnail_jpeg")
                    .await?;
                let geometry = world
                    .wait(
                        call(
                            world,
                            "asyncio:to_thread",
                            Args::new([probe_video_geometry.clone(), media_path.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                if world.is_true(&geometry).await? {
                    world
                        .call(&media_kwargs.get(), "update", Args::new([geometry.clone()]))
                        .await?;
                    thumb_path = world
                        .wait(
                            call(
                                world,
                                "asyncio:to_thread",
                                Args::new([
                                    video_thumbnail_jpeg.clone(),
                                    media_path.clone(),
                                    world
                                        .call(&geometry, "get", Args::new([text("duration")]))
                                        .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                    if world.is_true(&thumb_path).await? {
                        let new_9 = thumb_path.clone();
                        put_item(world, &media_kwargs.get(), &text("thumbnail"), new_9).await?;
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let scaled_budgets = world
            .look_up("plugins.platforms.telegram.telegram_media_budget:scaled_budgets")
            .await?;
        world
            .call(
                &media_kwargs.get(),
                "update",
                Args::new([item(
                    world,
                    &world
                        .call(
                            &scaled_budgets,
                            "__call__",
                            Args::new([
                                list(vec![media_path.clone(), thumb_path.clone()]),
                                Val::Float(0.0),
                            ]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?]),
            )
            .await?;
        let send_media_retrying = Shared::of(
            world
                .look_up("plugins.platforms.telegram.telegram_media_retry:send_media_retrying")
                .await?,
        );
        let done_10 = block(async {
let scope_11 = call(world, "builtins:open", Args::new([media_path.clone(), text("rb")])).await?;
let entered_13 = enter(world, &scope_11).await?;
let done_12 = block(async {
let f = Shared::of(entered_13);
let upload = world.closure("plugins.platforms.telegram.standalone:_telegram_send_one_media.<locals>.upload", &[], telegram_send_one_media_upload, vec![], &[("bot", &bot), ("chat_id", &chat_id), ("ext", &ext), ("f", &f), ("force_document", &force_document), ("is_voice", &is_voice), ("media_kwargs", &media_kwargs), ("send_media_retrying", &send_media_retrying)]);
let mut done_14 = block(async {
return Ok(Flow::Return(world.wait(world.call(&upload, "__call__", Args::default()).await?).await?));
}).await;
if let Err(error_15) = &done_14 {
let error_15 = error_15.clone();
if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
let media_err = Val::from(error_15.clone());
done_14 = block(async {
if world.is_true(&call(world, "plugins.platforms.telegram.standalone:_is_telegram_thread_not_found", Args::new([media_err.clone()])).await?).await? && world.is_true(&world.call(&media_kwargs.get(), "get", Args::new([text("message_thread_id")])).await?).await? {
world.call(&world.look_up("plugins.platforms.telegram.standalone:logger").await?, "warning", Args::new([text("Thread %s not found for media send, retrying without message_thread_id"), world.call(&media_kwargs.get(), "pop", Args::new([text("message_thread_id")])).await?])).await?;
} else if world.is_true(&world.call(&media_kwargs.get(), "get", Args::new([text("parse_mode")])).await?).await? && world.is_true(&call(world, "plugins.platforms.telegram.standalone:is_entity_parse_error", Args::new([media_err.clone(), Val::tuple([text("parse"), text("caption")])])).await?).await? {
world.call(&world.look_up("plugins.platforms.telegram.standalone:logger").await?, "warning", Args::new([text("Caption parse failed for media send, retrying plain: %s"), call(world, "plugins.platforms.telegram.standalone:_sanitize_error_text", Args::new([media_err.clone()])).await?])).await?;
world.call(&media_kwargs.get(), "pop", Args::new([text("parse_mode"), Val::None])).await?;
if !world.is_true(&has_html).await? && world.is_true(&world.call(&media_kwargs.get(), "get", Args::new([text("caption")])).await?).await? {
let new_16 = call(world, "plugins.platforms.telegram.standalone:_strip_mdv2_safe", Args::new([item(world, &media_kwargs.get(), &text("caption")).await?])).await?;
put_item(world, &media_kwargs.get(), &text("caption"), new_16).await?;
}
}
else {
return Err(error_15.clone());
}
world.call(&f.get(), "seek", Args::new([Val::Int(0)])).await?;
return Ok(Flow::Return(world.wait(world.call(&upload, "__call__", Args::default()).await?).await?));
}).await;
}
}
match done_14? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_11, done_12).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        let end_17 = block(async {
            if world.is_true(&thumb_path).await? {
                let scope_18 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_18).await?;
                let done_19 = block(async {
                    call(world, "os:remove", Args::new([thumb_path.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_18, done_19).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_17 {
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

/// `plugins.platforms.telegram.standalone:_telegram_send_one_media.<locals>.upload`
fn telegram_send_one_media_upload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bot = locals.shared("bot");
        let chat_id = locals.shared("chat_id");
        let ext = locals.shared("ext");
        let f = locals.shared("f");
        let force_document = locals.shared("force_document");
        let is_voice = locals.shared("is_voice");
        let media_kwargs = locals.shared("media_kwargs");
        let send_media_retrying = locals.shared("send_media_retrying");
        world.call(&send_media_retrying.get(), "__call__", Args::new([world.closure("plugins.platforms.telegram.standalone:_telegram_send_one_media.<locals>.upload.<locals>.<lambda>", &[], telegram_send_one_media_upload_lambda, vec![], &[("bot", &bot), ("chat_id", &chat_id), ("ext", &ext), ("f", &f), ("force_document", &force_document), ("is_voice", &is_voice), ("media_kwargs", &media_kwargs)]), world.closure("plugins.platforms.telegram.standalone:_telegram_send_one_media.<locals>.upload.<locals>.<lambda>", &[], telegram_send_one_media_upload_lambda_2, vec![], &[("f", &f)]), text("media upload")])).await
    })
}

/// `plugins.platforms.telegram.standalone:_telegram_send_one_media.<locals>.upload.<locals>.<lambda>`
fn telegram_send_one_media_upload_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bot = locals.shared("bot");
        let chat_id = locals.shared("chat_id");
        let ext = locals.shared("ext");
        let f = locals.shared("f");
        let force_document = locals.shared("force_document");
        let is_voice = locals.shared("is_voice");
        let media_kwargs = locals.shared("media_kwargs");
        Ok(call(
            world,
            "plugins.platforms.telegram.standalone:_telegram_send_media",
            Args::new([
                bot.get(),
                chat_id.get(),
                f.get(),
                ext.get(),
                is_voice.get(),
                force_document.get(),
            ])
            .all_named(&media_kwargs.get(), world)
            .await?,
        )
        .await?)
    })
}

/// `plugins.platforms.telegram.standalone:_telegram_send_one_media.<locals>.upload.<locals>.<lambda>`
fn telegram_send_one_media_upload_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let f = locals.shared("f");
        Ok(world
            .call(&f.get(), "seek", Args::new([Val::Int(0)]))
            .await?)
    })
}

/// `plugins.platforms.telegram.standalone:_send_telegram`
fn send_telegram(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let chat_id = locals.take("chat_id");
        let mut message = locals.take("message");
        let mut media_files = locals.take("media_files");
        let thread_id = locals.take("thread_id");
        let disable_link_previews = locals.take("disable_link_previews");
        let force_document = locals.take("force_document");
        let extra = locals.take("extra");
        let notify = locals.take("notify");
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 = thread_id.clone();
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &call(
                                                world,
                                                "builtins:str",
                                                Args::new([thread_id.clone()]),
                                            )
                                            .await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                    "lstrip",
                                    Args::new([text("-")]),
                                )
                                .await?,
                            "isdigit",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.all(&call(world, "plugins.platforms.telegram.standalone:_error", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("Telegram topic '");
shown_2 += &shown(world, &thread_id, ' ', "").await?;
shown_2.push_str("' is a name, not a thread id: a direct send cannot resolve named topics. Use telegram:<chat_id>:<numeric thread id>, or deliver through a cron job while the gateway is running.");
Val::from(shown_2) }])).await?, world).await?;
                new_1.put(text("retryable"), Val::Bool(true));
                new_1.done()
            });
        }
        let deliveryoutcome = world
            .look_up("gateway.platforms._shared:DeliveryOutcome")
            .await?;
        let [part_4, part_5] = unpack(
            world,
            &Val::tuple([
                Val::None,
                world
                    .call(&deliveryoutcome, "__call__", Args::default())
                    .await?,
            ]),
        )
        .await?;
        let mut last_msg = part_4;
        let outcome = part_5;
        let mut e = Val::None;
        let mut done_6 = block(async {
let is_visually_empty = world.look_up("plugins.platforms.telegram.telegram_outbound:is_visually_empty").await?;
let notification_kwargs = world.look_up("plugins.platforms.telegram.telegram_outbound:notification_kwargs").await?;
let resolve_notifications_mode = world.look_up("plugins.platforms.telegram.telegram_outbound:resolve_notifications_mode").await?;
let send_album_standalone = world.look_up("plugins.platforms.telegram.telegram_outbound:send_album_standalone").await?;
let send_rich_standalone = world.look_up("plugins.platforms.telegram.telegram_outbound:send_rich_standalone").await?;
if world.is_true(&world.call(&is_visually_empty, "__call__", Args::new([message.clone()])).await?).await? {
message = text("");
}
let [part_7, part_8, part_9] = unpack(world, &call(world, "plugins.platforms.telegram.standalone:_telegram_format", Args::new([message.clone()])).await?).await?;
let mut formatted = part_7;
let send_parse_mode = part_8;
let has_html = part_9;
let bot = call(world, "plugins.platforms.telegram.standalone:_telegram_bot", Args::new([token.clone(), extra.clone()])).await?;
let normalize_telegram_chat_id = world.look_up("plugins.platforms.telegram.telegram_ids:normalize_telegram_chat_id").await?;
let baseplatformadapter = world.look_up("gateway.platforms.base:BasePlatformAdapter").await?;
let utf16_len = world.look_up("gateway.platforms.base:utf16_len").await?;
let int_chat_id = world.call(&normalize_telegram_chat_id, "__call__", Args::new([chat_id.clone()])).await?;
media_files = { let first_10 = media_files.clone();
if world.is_true(&first_10).await? { first_10 } else { list(vec![]) } };
let thread_kwargs = { let new_11 = NewDict::default();
new_11.all(&call(world, "plugins.platforms.telegram.standalone:_telegram_thread_kwargs", Args::new([thread_id.clone()])).await?, world).await?;
new_11.all(&world.call(&notification_kwargs, "__call__", Args::new([world.call(&resolve_notifications_mode, "__call__", Args::default()).await?, notify.clone()])).await?, world).await?;
new_11.done() };
let text_kwargs = { let new_12 = NewDict::default();
new_12.all(&thread_kwargs, world).await?;
new_12.all(&if world.is_true(&disable_link_previews).await? { { let new_13 = NewDict::default();
new_13.put(text("disable_web_page_preview"), Val::Bool(true));
new_13.done() } } else { NewDict::default().done() }, world).await?;
new_12.done() };
let [part_14, part_15] = unpack(world, &Val::tuple([list(vec![]), Val::None])).await?;
let mut warnings = part_14;
let mut tg_caption = part_15;
if world.is_true(&message).await? && !world.is_true(&media_files).await? {
let rich = world.wait(world.call(&send_rich_standalone, "__call__", Args::new([bot.clone(), { let new_16 = NewDict::default();
new_16.all(&{ let first_17 = extra.clone();
if world.is_true(&first_17).await? { first_17 } else { NewDict::default().done() } }, world).await?;
new_16.put(text("disable_link_previews"), disable_link_previews.clone());
new_16.done() }, chat_id.clone(), message.clone()]).with("thread_id", thread_id.clone()).with("notify", notify.clone())).await?).await?;
if !rich.is_none() {
return Ok(Flow::Return(call(world, "plugins.platforms.telegram.standalone:_rich_send_result", Args::new([rich.clone(), chat_id.clone(), outcome.clone()])).await?));
}
}
let [part_18, part_19] = unpack(world, &call(world, "plugins.platforms.telegram.standalone:_media_caption_split", Args::new([message.clone(), media_files.clone()])).await?).await?;
let cap = part_18;
let _unused = part_19;
if !cap.is_none() && (ordered(world, &world.call(&utf16_len, "__call__", Args::new([formatted.clone()])).await?, &world.look_up("plugins.platforms.telegram.standalone:_TELEGRAM_CAPTION_LIMIT").await?, std::cmp::Ordering::is_le).await?) {
let [part_20, part_21] = unpack(world, &Val::tuple([formatted.clone(), text("")])).await?;
tg_caption = part_20;
formatted = part_21;
}
let mut chunks = Val::None;
if !(world.is_true(&world.call(&formatted, "strip", Args::default()).await?).await?) {
chunks = list(vec![]);
} else if world.is_true(&has_html).await? {
chunks = world.call(&baseplatformadapter, "truncate_message", Args::new([formatted.clone(), Val::Int(4096)]).with("len_fn", utf16_len.clone())).await?;
}
else {
let split_formatted_mdv2 = world.look_up("plugins.platforms.telegram.telegram_chunking:split_formatted_mdv2").await?;
chunks = world.call(&split_formatted_mdv2, "__call__", Args::new([formatted.clone(), Val::Int(4096), world.get(&baseplatformadapter, "truncate_message").await?, utf16_len.clone()])).await?;
}
let mut each_22 = Each::of(world, &chunks).await?;
while let Some(thing_23) = each_22.next(world).await? {
let chunk = thing_23;
last_msg = world.wait(call(world, "plugins.platforms.telegram.standalone:_telegram_send_text_chunk", Args::new([bot.clone(), int_chat_id.clone(), chunk.clone(), send_parse_mode.clone(), has_html.clone(), text_kwargs.clone()]).with("outcome", outcome.clone())).await?).await?;
world.call(&outcome, "landed", Args::new([call(world, "builtins:getattr", Args::new([last_msg.clone(), text("message_id"), Val::None])).await?])).await?;
}
let mut album = Val::None;
if world.is_true(&{ album = call(world, "plugins.platforms.telegram.standalone:_telegram_album_paths", Args::new([media_files.clone(), force_document.clone(), tg_caption.clone()])).await?; album.clone() }).await? {
let result = world.wait(world.call(&send_album_standalone, "__call__", Args::new([bot.clone(), { let first_24 = extra.clone();
if world.is_true(&first_24).await? { first_24 } else { NewDict::default().done() } }, chat_id.clone(), album.clone()]).with("thread_id", thread_id.clone()).with("notify", notify.clone())).await?).await?;
let detail = { let first_25 = world.get(&result, "raw_response").await?;
if world.is_true(&first_25).await? { first_25 } else { NewDict::default().done() } };
warnings = change(world, Op::Add, &warnings, &list({ let mut all_26 = Vec::new();
let mut each_27 = Each::of(world, &world.call(&detail, "get", Args::new([text("failed"), Val::tuple([])])).await?).await?;
while let Some(thing_28) = each_27.next(world).await? {
let [part_29, part_30] = unpack(world, &thing_28).await?;
let path = part_29;
let err = part_30;
all_26.push(call(world, "plugins.platforms.telegram.standalone:_sanitize_error_text", Args::new([{ let mut shown_31 = String::new();
shown_31.push_str("Failed to send Telegram photo ");
shown_31 += &shown(world, &path, ' ', "").await?;
shown_31.push_str(": ");
shown_31 += &shown(world, &err, ' ', "").await?;
Val::from(shown_31) }])).await?);
}
all_26 })).await?;
if world.is_true(&world.call(&detail, "get", Args::new([text("ambiguous")])).await?).await? {
world.call(&outcome, "ambiguous", Args::default()).await?;
world.call(&warnings, "append", Args::new([text("Telegram never confirmed a photo album; it may already be in the chat, so it was not resent")])).await?;
}
if !(world.is_true(&world.get(&result, "success").await?).await?) && !(world.is_true(&world.call(&detail, "get", Args::new([text("failed")])).await?).await?) && !(world.is_true(&world.call(&detail, "get", Args::new([text("refused")])).await?).await?) {
world.call(&warnings, "append", Args::new([call(world, "plugins.platforms.telegram.standalone:_sanitize_error_text", Args::new([{ let mut shown_32 = String::new();
shown_32.push_str("Failed to send Telegram photo album: ");
shown_32 += &shown(world, &world.get(&result, "error").await?, ' ', "").await?;
Val::from(shown_32) }])).await?])).await?;
}
media_files = list({ let mut all_33 = Vec::new();
let mut each_34 = Each::of(world, &world.call(&detail, "get", Args::new([text("refused"), Val::tuple([])])).await?).await?;
while let Some(thing_35) = each_34.next(world).await? {
let path = thing_35;
all_33.push(Val::tuple([path.clone(), Val::Bool(false)]));
}
all_33 });
last_msg = { let first_36 = last_msg.clone();
if world.is_true(&first_36).await? { first_36 } else { if world.is_true(&world.get(&result, "success").await?).await? { call(world, "plugins.platforms.telegram.standalone:SimpleNamespace", Args::default().with("message_id", Val::None)).await? } else { Val::None } } };
}
let mut cap_err = Val::None;
let mut each_37 = Each::of(world, &media_files).await?;
while let Some(thing_38) = each_37.next(world).await? {
let [part_39, part_40] = unpack(world, &thing_38).await?;
let media_path = part_39;
let is_voice = part_40;
if !(world.is_true(&call(world, "posixpath:exists", Args::new([media_path.clone()])).await?).await?) {
world.call(&warnings, "append", Args::new([{ let mut shown_41 = String::new();
shown_41.push_str("Media file not found, skipping: ");
shown_41 += &shown(world, &media_path, ' ', "").await?;
Val::from(shown_41) }])).await?;
world.call(&world.look_up("plugins.platforms.telegram.standalone:logger").await?, "warning", Args::new([item(world, &warnings, &Val::Int(-1)).await?])).await?;
if !tg_caption.is_none() && last_msg.is_none() {
let mut done_42 = block(async {
last_msg = world.wait(call(world, "plugins.platforms.telegram.standalone:_send_telegram_message_with_retry", Args::new([bot.clone()]).with("chat_id", int_chat_id.clone()).with("text", tg_caption.clone()).with("parse_mode", send_parse_mode.clone()).all_named(&text_kwargs, world).await?).await?).await?;
tg_caption = Val::None;
Ok(Flow::Next)
}).await;
if let Err(error_43) = &done_42 {
let error_43 = error_43.clone();
if takes(world, &error_43, &world.name("builtins:Exception")?).await? {
cap_err = Val::from(error_43.clone());
done_42 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.standalone:logger").await?, "warning", Args::new([text("Telegram caption-fallback send failed for missing media: %s"), call(world, "plugins.platforms.telegram.standalone:_sanitize_error_text", Args::new([cap_err.clone()])).await?])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_42? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
}
continue;
}
let mut done_44 = block(async {
last_msg = world.wait(call(world, "plugins.platforms.telegram.standalone:_telegram_send_one_media", Args::new([bot.clone(), int_chat_id.clone(), media_path.clone(), is_voice.clone()]).with("caption", tg_caption.clone()).with("parse_mode", send_parse_mode.clone()).with("has_html", has_html.clone()).with("thread_kwargs", thread_kwargs.clone()).with("force_document", force_document.clone())).await?).await?;
Ok(Flow::Next)
}).await;
if let Err(error_45) = &done_44 {
let error_45 = error_45.clone();
if takes(world, &error_45, &world.name("builtins:Exception")?).await? {
e = Val::from(error_45.clone());
done_44 = block(async {
last_msg = call(world, "plugins.platforms.telegram.standalone:_record_media_failure", Args::new([e.clone(), media_path.clone(), warnings.clone(), last_msg.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_44? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
}
if last_msg.is_none() {
return Ok(Flow::Return({ let new_46 = NewDict::default();
new_46.put(text("error"), world.look_up("plugins.platforms.telegram.standalone:_NO_DELIVERABLE").await?);
new_46.all(&if world.is_true(&warnings).await? { { let new_47 = NewDict::default();
new_47.put(text("warnings"), warnings.clone());
new_47.done() } } else { NewDict::default().done() }, world).await?;
new_46.done() }));
}
return Ok(Flow::Return(call(world, "plugins.platforms.telegram.standalone:_success", Args::new([chat_id.clone(), warnings.clone()]).all_named(&if !world.get(&last_msg, "message_id").await?.is_none() { { let new_48 = NewDict::default();
new_48.put(text("message_id"), call(world, "builtins:str", Args::new([world.get(&last_msg, "message_id").await?])).await?);
new_48.done() } } else { NewDict::default().done() }, world).await?.all_named(&world.call(&outcome, "split_fields", Args::default()).await?, world).await?).await?));
}).await;
        if let Err(error_49) = &done_6 {
            let error_49 = error_49.clone();
            if takes(world, &error_49, &world.name("builtins:ImportError")?).await? {
                done_6 = block(async {
                    return Ok(Flow::Return({
                        let new_50 = NewDict::default();
                        new_50.put(text("error"), {
                            let mut shown_51 = String::new();
                            shown_51.push_str("python-telegram-bot not installed. Run: ");
                            shown_51 += &shown(
                                world,
                                &call(
                                    world,
                                    "plugins.platforms.telegram.standalone:install_hint",
                                    Args::new([text("telegram")]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_51)
                        });
                        new_50.put(text("retryable"), Val::Bool(true));
                        new_50.done()
                    }));
                })
                .await;
            } else if takes(world, &error_49, &world.name("builtins:Exception")?).await? {
                e = Val::from(error_49.clone());
                done_6 = block(async {
                    let kinds = world
                        .look_up("plugins.platforms.telegram.telegram_send_errors")
                        .await?;
                    return Ok(Flow::Return(
                        world
                            .call(
                                &outcome,
                                "failure",
                                Args::new([call(
                                    world,
                                    "plugins.platforms.telegram.standalone:_error",
                                    Args::new([{
                                        let mut shown_52 = String::new();
                                        shown_52.push_str("Telegram send failed: ");
                                        shown_52 += &shown(world, &e, ' ', "").await?;
                                        Val::from(shown_52)
                                    }]),
                                )
                                .await?])
                                .with(
                                    "never_sent",
                                    Val::Bool(
                                        last_msg.is_none()
                                            && (contains(
                                                world,
                                                &Val::tuple([
                                                    world.get(&kinds, "REFUSED").await?,
                                                    world.get(&kinds, "FLOOD").await?,
                                                    world.get(&kinds, "UNSENT").await?,
                                                ]),
                                                &world
                                                    .call(
                                                        &kinds,
                                                        "send_error_kind",
                                                        Args::new([e.clone()]),
                                                    )
                                                    .await?,
                                            )
                                            .await?),
                                    ),
                                ),
                            )
                            .await?,
                    ));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.standalone:_telegram_bot",
        telegram_bot
    ),
    code!(
        "plugins.platforms.telegram.standalone:_telegram_send_one_media",
        telegram_send_one_media
    ),
    code!(
        "plugins.platforms.telegram.standalone:_send_telegram",
        send_telegram
    ),
];
