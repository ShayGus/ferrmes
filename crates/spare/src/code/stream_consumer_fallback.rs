//! `gateway.stream_consumer_fallback` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.stream_consumer_fallback:StreamFallbackMixin._send_fallback_final`
fn stream_fallback_mixin_send_fallback_final(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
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
            world.call(&world.look_up("gateway.stream_consumer_fallback:logger").await?, "warning", Args::new([text("suppressing the fallback continuation: the connector already declined this destination for this run")])).await?;
            return Ok(Val::None);
        }
        if world
            .is_true(&world.call(&this, "_turn_reset", Args::default()).await?)
            .await?
        {
            return Ok(Val::None);
        }
        let final_text = call(
            world,
            "gateway.stream_consumer_fallback:ensure_closed_code_fences",
            Args::new([world
                .call(&this, "_clean_for_display", Args::new([text_.clone()]))
                .await?]),
        )
        .await?;
        world.set(&this, "_fragment_cut", Val::None).await?;
        let mut continuation = world
            .call(&this, "_continuation_text", Args::new([final_text.clone()]))
            .await?;
        let mut stale_message_id = world.get(&this, "_message_id").await?;
        if (!world.get(&this, "_fragment_cut").await?.is_none())
            && world.is_true(&stale_message_id).await?
        {
            if world
                .is_true(
                    &world
                        .wait(
                            world
                                .call(
                                    &this,
                                    "_delete_fragment_preview",
                                    Args::new([stale_message_id.clone()]),
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?
            {
                stale_message_id = Val::None;
            } else {
                continuation = world
                    .call(
                        &item(
                            world,
                            &final_text,
                            &slice(
                                world,
                                world.get(&this, "_fragment_cut").await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        "lstrip",
                        Args::default(),
                    )
                    .await?;
            }
            if world
                .is_true(&world.call(&this, "_turn_reset", Args::default()).await?)
                .await?
            {
                return Ok(Val::None);
            }
        }
        world
            .set(&this, "_fallback_final_send", Val::Bool(false))
            .await?;
        if !(world
            .is_true(&world.call(&continuation, "strip", Args::default()).await?)
            .await?)
        {
            continuation = world
                .wait(
                    world
                        .call(
                            &this,
                            "_fallback_when_nothing_unseen",
                            Args::new([final_text.clone()]),
                        )
                        .await?,
                )
                .await?;
            if continuation.is_none() {
                return Ok(Val::None);
            }
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(&this, "_fallback_len_budget", Args::default())
                .await?,
        )
        .await?;
        let len_fn = part_1;
        let raw_limit = part_2;
        let chunks = world
            .call(
                &this,
                "_split_text_chunks",
                Args::new([
                    continuation.clone(),
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(500),
                            op(world, Op::Sub, &raw_limit, &Val::Int(100)).await?,
                        ]),
                    )
                    .await?,
                ])
                .with("len_fn", len_fn.clone()),
            )
            .await?;
        if world
            .is_true(
                &world
                    .wait(
                        world
                            .call(
                                &this,
                                "_ceiling_fallback_file",
                                Args::new([final_text.clone(), chunks.clone()]),
                            )
                            .await?,
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut last_message_id = Val::None;
        let mut last_successful_chunk = text("");
        let mut sent_any_chunk = Val::Bool(false);
        let anchor = if equal(world, &continuation, &final_text).await? {
            world.get(&this, "_initial_reply_to_id").await?
        } else {
            Val::None
        };
        let mut result = Val::None;
        let mut exc = Val::None;
        let mut shown_ = Val::None;
        let mut each_3 = Each::of(world, &chunks).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let chunk = thing_4;
            if world
                .is_true(&world.call(&this, "_turn_reset", Args::default()).await?)
                .await?
            {
                return Ok(Val::None);
            }
            let mut done_5 = block(async {
                result = world
                    .wait(
                        world
                            .call(
                                &this,
                                "_send_with_flood_retry",
                                Args::default()
                                    .with("content", chunk.clone())
                                    .with(
                                        "reply_to",
                                        if world.is_true(&sent_any_chunk).await? {
                                            Val::None
                                        } else {
                                            anchor.clone()
                                        },
                                    )
                                    .with(
                                        "retry_log",
                                        text("Flood control on fallback send, retrying in %.1fs"),
                                    ),
                            )
                            .await?,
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
                        if !(world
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
                            .await?)
                        {
                            return Err(error_6.clone());
                        }
                        let [part_7, part_8] =
                            unpack(world, &Val::tuple([Val::None, Val::Bool(true)])).await?;
                        result = part_7;
                        shown_ = part_8;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            } else if matches!(done_5, Ok(Flow::Next)) {
                done_5 = block(async {
                    shown_ = {
                        let first_10 =
                            call(world, "builtins:bool", Args::new([result.clone()])).await?;
                        if world.is_true(&first_10).await? {
                            {
                                let first_9 = Val::Bool(
                                    !(world.is_true(&world.get(&result, "success").await?).await?),
                                );
                                if world.is_true(&first_9).await? {
                                    world
                                        .wait(
                                            world
                                                .call(
                                                    &this,
                                                    "_uncertain_send_fully_shown",
                                                    Args::new([result.clone()]),
                                                )
                                                .await?,
                                        )
                                        .await?
                                } else {
                                    first_9
                                }
                            }
                        } else {
                            first_10
                        }
                    };
                    Ok(Flow::Next)
                })
                .await;
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world.is_true(&shown_).await? {
                world
                    .call(&this, "_ceiling_note_unknown", Args::default())
                    .await?;
                sent_any_chunk = Val::Bool(true);
                last_successful_chunk = chunk.clone();
                continue;
            }
            if !world.is_true(&result).await?
                || !(world.is_true(&world.get(&result, "success").await?).await?)
            {
                world
                    .set(&this, "_already_sent", sent_any_chunk.clone())
                    .await?;
                world
                    .set(&this, "_turn_split_delivery", {
                        let first_11 = world.get(&this, "_turn_split_delivery").await?;
                        if world.is_true(&first_11).await? {
                            first_11
                        } else {
                            sent_any_chunk.clone()
                        }
                    })
                    .await?;
                if world.is_true(&sent_any_chunk).await?
                    || !world.is_true(&stale_message_id).await?
                {
                    world
                        .set(&this, "_message_id", last_message_id.clone())
                        .await?;
                    world
                        .set(&this, "_last_sent_text", last_successful_chunk.clone())
                        .await?;
                } else {
                    world
                        .set(&this, "_message_id", stale_message_id.clone())
                        .await?;
                }
                world.set(&this, "_fallback_prefix", text("")).await?;
                return Ok(Val::None);
            }
            world
                .call(&this, "_ceiling_observe", Args::new([result.clone()]))
                .await?;
            sent_any_chunk = Val::Bool(true);
            last_successful_chunk = chunk.clone();
            last_message_id = {
                let first_12 = world.get(&result, "message_id").await?;
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    last_message_id.clone()
                }
            };
            world
                .call(&this, "_notify_new_message", Args::default())
                .await?;
        }
        if world.is_true(&stale_message_id).await?
            && (!equal(world, &stale_message_id, &last_message_id).await?)
            && !(world
                .is_true(
                    &world
                        .get(&this, "_fallback_preserve_partial_messages")
                        .await?,
                )
                .await?)
            && (equal(world, &continuation, &final_text).await?)
        {
            world
                .wait(
                    world
                        .call(
                            &this,
                            "_delete_previews",
                            Args::new([list(vec![stale_message_id.clone()])])
                                .with("label", text("Fallback partial"))
                                .with("skip_sentinel", Val::Bool(false))
                                .with("retry_on_false", Val::Bool(true)),
                        )
                        .await?,
                )
                .await?;
        }
        world
            .set(&this, "_message_id", last_message_id.clone())
            .await?;
        world.set(&this, "_already_sent", Val::Bool(true)).await?;
        world
            .call(
                &this,
                "_mark_final_delivered",
                Args::default().with("record", final_text.clone()),
            )
            .await?;
        world
            .set(
                &this,
                "_last_sent_text",
                item(world, &chunks, &Val::Int(-1)).await?,
            )
            .await?;
        world.set(&this, "_fallback_prefix", text("")).await?;
        world
            .set(
                &this,
                "_fallback_preserve_partial_messages",
                Val::Bool(false),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "gateway.stream_consumer_fallback:StreamFallbackMixin._send_fallback_final",
    stream_fallback_mixin_send_fallback_final
)];
