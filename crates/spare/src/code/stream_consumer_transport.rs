//! `gateway.stream_consumer_transport` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.stream_consumer_transport:StreamTransportMixin._send_draft_frame`
fn stream_transport_mixin_send_draft_frame(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        if world.get(&this, "_draft_id").await?.is_none() {
            world
                .set(&this, "_use_draft_streaming", Val::Bool(false))
                .await?;
            return Ok(Val::Bool(false));
        }
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = world
                .wait(
                    world
                        .call(
                            &world.get(&this, "adapter").await?,
                            "send_draft",
                            Args::default()
                                .with("chat_id", world.get(&this, "chat_id").await?)
                                .with("draft_id", world.get(&this, "_draft_id").await?)
                                .with("content", text_.clone())
                                .with(
                                    "metadata",
                                    world
                                        .call(&this, "_draft_metadata", Args::default())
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
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("gateway.stream_consumer_transport:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text(
                                    "send_draft raised, disabling draft transport for this run: %s",
                                ),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
if world.is_true(&call(world, "builtins:getattr", Args::new([result.clone(), text("success"), Val::Bool(false)])).await?).await? {
let raw_response = call(world, "builtins:getattr", Args::new([result.clone(), text("raw_response"), Val::None])).await?;
if world.is_instance(&raw_response, &world.name("builtins:dict")?).await? && world.is_true(&world.call(&raw_response, "get", Args::new([text("skipped")])).await?).await? {
world.call(&this, "_defer_draft_retry", Args::new([result.clone()])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
world.set(&this, "_last_sent_text", text_.clone()).await?;
world.set(&this, "_draft_retry_until", Val::Float(0.0)).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
let declined_send = world.look_up("gateway.relay.egress:declined_send").await?;
if world.is_true(&world.call(&declined_send, "__call__", Args::new([result.clone()])).await?).await? {
world.call(&world.look_up("gateway.stream_consumer_transport:logger").await?, "warning", Args::new([text("send_draft DECLINED by the connector's egress guard; suppressing every later send for this run (the destination is not approved for this connection)")])).await?;
world.set(&this, "_egress_declined", Val::Bool(true)).await?;
} else if world.is_true(&world.call(&this, "_defer_draft_retry", Args::new([result.clone()])).await?).await? {
return Ok(Flow::Return(Val::Bool(true)));
}
world.call(&world.look_up("gateway.stream_consumer_transport:logger").await?, "debug", Args::new([text("send_draft returned success=False, disabling draft transport: %s"), call(world, "builtins:getattr", Args::new([result.clone(), text("error"), text("unknown")])).await?])).await?;
Ok(Flow::Next)
}).await;
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let own_3 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_3, "_draft_failures").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_3, "_draft_failures", new).await?;
        world
            .set(&this, "_use_draft_streaming", Val::Bool(false))
            .await?;
        Ok(Val::Bool(false))
    })
}

/// `gateway.stream_consumer_transport:StreamTransportMixin._first_send`
fn stream_transport_mixin_first_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let finalize = locals.take("finalize");
        let raw_text = locals.take("raw_text");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), text("_egress_declined"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            world.call(&world.look_up("gateway.stream_consumer_transport:logger").await?, "warning", Args::new([text("suppressing the plain-send fallback: the connector already declined this destination for this run")])).await?;
            return Ok(Val::Bool(false));
        }
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = world
                .wait(
                    world
                        .call(
                            &world.get(&this, "adapter").await?,
                            "send",
                            Args::default()
                                .with("chat_id", world.get(&this, "chat_id").await?)
                                .with("content", text_.clone())
                                .with("reply_to", world.get(&this, "_initial_reply_to_id").await?)
                                .with(
                                    "metadata",
                                    world
                                        .call(
                                            &this,
                                            "_metadata_for_send",
                                            Args::default().with("final", finalize.clone()).with(
                                                "expect_edits",
                                                Val::Bool(!world.is_true(&finalize).await?),
                                            ),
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
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("gateway.stream_consumer_transport:logger")
                                .await?,
                            "error",
                            Args::new([text("Stream first send error: %s"), exc.clone()])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    if world
                        .is_true(
                            &world
                                .wait(
                                    world
                                        .call(
                                            &this,
                                            "_uncertain_send_fully_shown",
                                            Args::new([exc.clone()]),
                                        )
                                        .await?,
                                )
                                .await?,
                        )
                        .await?
                    {
                        return Ok(Flow::Return(
                            world
                                .call(
                                    &this,
                                    "_hold_ambiguous_first_send",
                                    Args::new([text_.clone(), raw_text.clone()])
                                        .with("finalize", finalize.clone()),
                                )
                                .await?,
                        ));
                    }
                    world
                        .set(&this, "_edit_supported", Val::Bool(false))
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
        if !(world.is_true(&world.get(&result, "success").await?).await?) {
            if world
                .is_true(
                    &world
                        .wait(
                            world
                                .call(
                                    &this,
                                    "_uncertain_send_fully_shown",
                                    Args::new([result.clone()]),
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?
            {
                return world
                    .call(
                        &this,
                        "_hold_ambiguous_first_send",
                        Args::new([text_.clone(), raw_text.clone()])
                            .with("finalize", finalize.clone()),
                    )
                    .await;
            }
            world
                .set(&this, "_edit_supported", Val::Bool(false))
                .await?;
            return Ok(Val::Bool(false));
        }
        world.set(&this, "_already_sent", Val::Bool(true)).await?;
        world.set(&this, "_last_sent_text", text_.clone()).await?;
        if world
            .is_true(&world.get(&result, "message_id").await?)
            .await?
        {
            world
                .call(
                    &this,
                    "_adopt_message_id",
                    Args::new([world.get(&result, "message_id").await?]),
                )
                .await?;
            world
                .call(
                    &this,
                    "_track_preview_ids_from_result",
                    Args::new([result.clone()]),
                )
                .await?;
        } else {
            world
                .call(&this, "_ceiling_note_unknown", Args::default())
                .await?;
            world
                .call(
                    &this,
                    "_enter_fallback_mode",
                    Args::new([world
                        .call(&this, "_visible_prefix", Args::default())
                        .await?]),
                )
                .await?;
            world.set(&this, "_message_id", text("__no_edit__")).await?;
        }
        world
            .call(&this, "_notify_new_message", Args::default())
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.stream_consumer_transport:StreamTransportMixin._on_edit_failure`
fn stream_transport_mixin_on_edit_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let result = locals.take("result");
        let text_ = locals.take("text");
        let finalize = locals.take("finalize");
        let is_turn_final = locals.take("is_turn_final");
        let declined_send = world.look_up("gateway.relay.egress:declined_send").await?;
        if world
            .is_true(
                &world
                    .call(&declined_send, "__call__", Args::new([result.clone()]))
                    .await?,
            )
            .await?
        {
            world.call(&world.look_up("gateway.stream_consumer_transport:logger").await?, "warning", Args::new([text("edit DECLINED by the connector's egress guard; suppressing every later send for this run (the destination is not approved for this connection)")])).await?;
            world
                .set(&this, "_egress_declined", Val::Bool(true))
                .await?;
            world
                .set(&this, "_edit_supported", Val::Bool(false))
                .await?;
            return Ok(Val::Bool(false));
        }
        let turn_final = {
            let first_1 = finalize.clone();
            if world.is_true(&first_1).await? {
                is_turn_final.clone()
            } else {
                first_1
            }
        };
        if world.is_true(&turn_final).await?
            && world
                .is_true(&world.get(&this, "cfg.cursor").await?)
                .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "_last_sent_text").await?,
                            "endswith",
                            Args::new([world.get(&this, "cfg.cursor").await?]),
                        )
                        .await?,
                )
                .await?
            && (equal(
                world,
                &world
                    .call(&this, "_visible_prefix", Args::default())
                    .await?,
                &text_,
            )
            .await?)
        {
            world
                .set(&this, "_final_content_delivered", Val::Bool(true))
                .await?;
            world
                .call(
                    &this,
                    "_record_turn_final_payload",
                    Args::new([text_.clone()]),
                )
                .await?;
        }
        let raw_response = call(
            world,
            "builtins:getattr",
            Args::new([result.clone(), text("raw_response"), Val::None]),
        )
        .await?;
        if world
            .is_instance(&raw_response, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&raw_response, "get", Args::new([text("partial_overflow")]))
                        .await?,
                )
                .await?
        {
            world
                .set(
                    &this,
                    "_message_id",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_3 = world
                                .call(&raw_response, "get", Args::new([text("last_message_id")]))
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                {
                                    let first_2 = world.get(&result, "message_id").await?;
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        world.get(&this, "_message_id").await?
                                    }
                                }
                            }
                        }]),
                    )
                    .await?,
                )
                .await?;
            let delivered_prefix = world
                .call(&raw_response, "get", Args::new([text("delivered_prefix")]))
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &raw_response,
                            "get",
                            Args::new([text("delivery_uncertain")]),
                        )
                        .await?,
                )
                .await?
            {
                let value_4 = Val::Bool(true);
                world
                    .set(&this, "_delivery_uncertain", value_4.clone())
                    .await?;
                world
                    .set(&this, "_preview_uncertain", value_4.clone())
                    .await?;
            }
            if world
                .is_instance(&delivered_prefix, &world.name("builtins:str")?)
                .await?
                && world.is_true(&delivered_prefix).await?
            {
                world
                    .set(&this, "_last_sent_text", delivered_prefix.clone())
                    .await?;
                world
                    .set(
                        &this,
                        "_fallback_preserve_partial_messages",
                        world
                            .call(&text_, "startswith", Args::new([delivered_prefix.clone()]))
                            .await?,
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "_enter_fallback_mode",
                        Args::new([delivered_prefix.clone()]),
                    )
                    .await?;
            } else {
                world
                    .set(
                        &this,
                        "_fallback_preserve_partial_messages",
                        Val::Bool(false),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "_enter_fallback_mode",
                        Args::new([world
                            .call(&this, "_visible_prefix", Args::default())
                            .await?]),
                    )
                    .await?;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            result.clone(),
                            text("continuation_message_ids"),
                            Val::tuple([]),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(&this, "_notify_new_message", Args::default())
                    .await?;
            }
            return Ok(Val::Bool(false));
        }
        let mut immediate_final_fallback = Val::Bool(false);
        if world
            .is_true(
                &world
                    .call(&this, "_is_flood_error", Args::new([result.clone()]))
                    .await?,
            )
            .await?
        {
            let own_5 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_5, "_flood_strikes").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_5, "_flood_strikes", new).await?;
            let mut backoff = call(
                world,
                "builtins:min",
                Args::new([
                    op(
                        world,
                        Op::Mul,
                        &world.get(&this, "_current_edit_interval").await?,
                        &Val::Int(2),
                    )
                    .await?,
                    Val::Float(10.0),
                ]),
            )
            .await?;
            let retry_after = call(
                world,
                "builtins:getattr",
                Args::new([result.clone(), text("retry_after"), Val::None]),
            )
            .await?;
            if world
                .is_instance(
                    &retry_after,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                )
                .await?
                && (ordered(world, &retry_after, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                backoff = call(
                    world,
                    "builtins:max",
                    Args::new([
                        backoff.clone(),
                        call(
                            world,
                            "builtins:min",
                            Args::new([
                                call(world, "builtins:float", Args::new([retry_after.clone()]))
                                    .await?,
                                world
                                    .look_up(
                                        "gateway.stream_consumer_transport:_MAX_EDIT_BACKOFF_SECS",
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            }
            world
                .set(&this, "_current_edit_interval", backoff.clone())
                .await?;
            world
                .call(
                    &world
                        .look_up("gateway.stream_consumer_transport:logger")
                        .await?,
                    "debug",
                    Args::new([
                        text("Flood control on edit (strike %d/%d), backoff interval → %.1fs"),
                        world.get(&this, "_flood_strikes").await?,
                        world.get(&this, "_MAX_FLOOD_STRIKES").await?,
                        world.get(&this, "_current_edit_interval").await?,
                    ]),
                )
                .await?;
            immediate_final_fallback = {
                let first_6 = turn_final.clone();
                if world.is_true(&first_6).await? {
                    Val::Bool(matches!(
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.get(&this, "adapter").await?,
                                text("FALLBACK_ON_FINAL_EDIT_FLOOD"),
                                Val::Bool(false)
                            ])
                        )
                        .await?,
                        Val::Bool(true)
                    ))
                } else {
                    first_6
                }
            };
            if (ordered(
                world,
                &world.get(&this, "_flood_strikes").await?,
                &world.get(&this, "_MAX_FLOOD_STRIKES").await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                && !world.is_true(&immediate_final_fallback).await?
            {
                world
                    .set(
                        &this,
                        "_last_edit_time",
                        call(world, "time:monotonic", Args::default()).await?,
                    )
                    .await?;
                return Ok(Val::Bool(false));
            }
            if world.is_true(&immediate_final_fallback).await? {
                world
                    .call(
                        &world
                            .look_up("gateway.stream_consumer_transport:logger")
                            .await?,
                        "debug",
                        Args::new([text(
                            "Turn-final edit hit flood control; entering fallback immediately",
                        )]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &world
                    .look_up("gateway.stream_consumer_transport:logger")
                    .await?,
                "debug",
                Args::new([
                    text("Edit failed (strikes=%d), entering fallback mode"),
                    world.get(&this, "_flood_strikes").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "_enter_fallback_mode",
                Args::new([world
                    .call(&this, "_visible_prefix", Args::default())
                    .await?]),
            )
            .await?;
        if !world.is_true(&immediate_final_fallback).await? {
            world
                .wait(
                    world
                        .call(&this, "_try_strip_cursor", Args::default())
                        .await?,
                )
                .await?;
        }
        Ok(Val::Bool(false))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.stream_consumer_transport:StreamTransportMixin._send_draft_frame",
        stream_transport_mixin_send_draft_frame
    ),
    code!(
        "gateway.stream_consumer_transport:StreamTransportMixin._first_send",
        stream_transport_mixin_first_send
    ),
    code!(
        "gateway.stream_consumer_transport:StreamTransportMixin._on_edit_failure",
        stream_transport_mixin_on_edit_failure
    ),
];
