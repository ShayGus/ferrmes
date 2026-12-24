//! `plugins.platforms.sms.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.sms.adapter:_standalone_send`
fn standalone_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pconfig = locals.take("pconfig");
        let chat_id = locals.take("chat_id");
        let message = locals.take("message");
        let auth_token = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = call(
                            world,
                            "builtins:getattr",
                            Args::new([pconfig.clone(), text("api_key"), Val::None]),
                        )
                        .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            {
                                let first_1 = call(
                                    world,
                                    "plugins.platforms.sms.adapter:_get_scoped_secret",
                                    Args::new([text("TWILIO_AUTH_TOKEN"), text("")]),
                                )
                                .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .look_up("plugins.platforms.sms.adapter:AIOHTTP_AVAILABLE")
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "plugins.platforms.sms.adapter:send_error",
                Args::new([text("aiohttp not installed. Run: pip install aiohttp")]),
            )
            .await;
        }
        let account_sid = call(
            world,
            "plugins.platforms.sms.adapter:_get_scoped_secret",
            Args::new([text("TWILIO_ACCOUNT_SID"), text("")]),
        )
        .await?;
        let from_number = call(
            world,
            "plugins.platforms.sms.adapter:_get_scoped_secret",
            Args::new([text("TWILIO_PHONE_NUMBER"), text("")]),
        )
        .await?;
        if !world.is_true(&account_sid).await?
            || !world.is_true(&auth_token).await?
            || !world.is_true(&from_number).await?
        {
            return call(world, "plugins.platforms.sms.adapter:send_error", Args::new([text("SMS not configured (TWILIO_ACCOUNT_SID, TWILIO_AUTH_TOKEN, TWILIO_PHONE_NUMBER required)")])).await;
        }
        let describe_proxy_error = world
            .look_up("gateway.platforms.base:describe_proxy_error")
            .await?;
        let resolve_proxy_url = world
            .look_up("gateway.platforms.base:resolve_proxy_url")
            .await?;
        let proxy_kwargs_for_aiohttp = world
            .look_up("gateway.platforms.base:proxy_kwargs_for_aiohttp")
            .await?;
        let proxy = world
            .call(&resolve_proxy_url, "__call__", Args::default())
            .await?;
        let mut done_3 = block(async {
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &proxy_kwargs_for_aiohttp,
                        "__call__",
                        Args::new([proxy.clone()]),
                    )
                    .await?,
            )
            .await?;
            let sess_kw = part_4;
            let req_kw = part_5;
            let [part_6, part_7] = unpack(
                world,
                &call(
                    world,
                    "plugins.platforms.sms.adapter:_messages_endpoint",
                    Args::new([account_sid.clone(), auth_token.clone()]),
                )
                .await?,
            )
            .await?;
            let url = part_6;
            let headers = part_7;
            let scope_8 = call(
                world,
                "plugins.platforms.sms.adapter:_new_session",
                Args::default().all_named(&sess_kw, world).await?,
            )
            .await?;
            let entered_10 = enter_async(world, &scope_8).await?;
            let done_9 = block(async {
                let session = entered_10;
                let form_data = call(
                    world,
                    "plugins.platforms.sms.adapter:_twilio_form",
                    Args::new([
                        from_number.clone(),
                        chat_id.clone(),
                        call(
                            world,
                            "plugins.platforms.sms.adapter:_strip_markdown_for_sms",
                            Args::new([message.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                let scope_11 = world
                    .call(
                        &session,
                        "post",
                        Args::new([url.clone()])
                            .with("data", form_data.clone())
                            .with("headers", headers.clone())
                            .all_named(&req_kw, world)
                            .await?,
                    )
                    .await?;
                let entered_13 = enter_async(world, &scope_11).await?;
                let done_12 = block(async {
                    let resp = entered_13;
                    let body = world
                        .wait(world.call(&resp, "json", Args::default()).await?)
                        .await?;
                    if ordered(
                        world,
                        &world.get(&resp, "status").await?,
                        &Val::Int(400),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        let error_msg = world
                            .call(
                                &body,
                                "get",
                                Args::new([
                                    text("message"),
                                    call(world, "builtins:str", Args::new([body.clone()])).await?,
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Return(
                            call(
                                world,
                                "plugins.platforms.sms.adapter:send_error",
                                Args::new([{
                                    let mut shown_14 = String::new();
                                    shown_14.push_str("Twilio API error (");
                                    shown_14 +=
                                        &shown(world, &world.get(&resp, "status").await?, ' ', "")
                                            .await?;
                                    shown_14.push_str("): ");
                                    shown_14 += &shown(world, &error_msg, ' ', "").await?;
                                    Val::from(shown_14)
                                }]),
                            )
                            .await?,
                        ));
                    }
                    return Ok(Flow::Return({
                        let new_15 = NewDict::default();
                        new_15.put(text("success"), Val::Bool(true));
                        new_15.put(text("platform"), text("sms"));
                        new_15.put(text("chat_id"), chat_id.clone());
                        new_15.put(
                            text("message_id"),
                            world
                                .call(&body, "get", Args::new([text("sid"), text("")]))
                                .await?,
                        );
                        new_15.done()
                    }));
                })
                .await;
                match leave_async(world, &scope_11, done_12).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave_async(world, &scope_8, done_9).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_16) = &done_3 {
            let error_16 = error_16.clone();
            if takes(world, &error_16, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_16.clone());
                done_3 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "plugins.platforms.sms.adapter:send_error",
                            Args::new([{
                                let mut shown_17 = String::new();
                                shown_17.push_str("SMS send failed: ");
                                shown_17 += &shown(
                                    world,
                                    &{
                                        let first_18 = world
                                            .call(
                                                &describe_proxy_error,
                                                "__call__",
                                                Args::new([e.clone(), proxy.clone()]),
                                            )
                                            .await?;
                                        if world.is_true(&first_18).await? {
                                            first_18
                                        } else {
                                            e.clone()
                                        }
                                    },
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_17)
                            }]),
                        )
                        .await?,
                    ));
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

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.sms.adapter:_standalone_send",
    standalone_send
)];
