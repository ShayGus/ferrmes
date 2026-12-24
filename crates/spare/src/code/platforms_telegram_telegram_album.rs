//! `plugins.platforms.telegram.telegram_album` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_album:send_photo_album`
fn send_photo_album(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let photos = locals.take("photos");
        let mut metadata = locals.take("metadata");
        let human_delay = locals.take("human_delay");
        let mut delivered = locals.take("delivered");
        let mut ambiguous = locals.take("ambiguous");
        let per_photo_fallback = locals.take("per_photo_fallback");
        let mut linked = locals.take("linked");
        let redact = world
            .look_up("plugins.platforms.telegram.adapter:_redact_telegram_error_text")
            .await?;
        let failed = list(vec![]);
        let deferred = list(vec![]);
        linked = call(
            world,
            "builtins:list",
            Args::new([{
                let first_1 = linked.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        let mut refused = list(vec![]);
        let mut inputmediaphoto = Val::None;
        let mut done_2 = block(async {
            inputmediaphoto = world.look_up("telegram:InputMediaPhoto").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ImportError")?).await? {
                done_2 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.telegram_album:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("[%s] InputMediaPhoto unavailable, sending photos one by one"),
                                world.get(&adapter, "name").await?,
                            ]),
                        )
                        .await?;
                    inputmediaphoto = Val::None;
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
        let chunks = if world.is_true(&inputmediaphoto).await? {
            list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([
                            Val::Int(0),
                            call(world, "builtins:len", Args::new([photos.clone()])).await?,
                            world
                                .look_up("plugins.platforms.telegram.telegram_album:ALBUM_LIMIT")
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let i = thing_6;
                    all_4.push(
                        item(
                            world,
                            &photos,
                            &slice(
                                world,
                                i.clone(),
                                op(
                                    world,
                                    Op::Add,
                                    &i,
                                    &world
                                        .look_up(
                                            "plugins.platforms.telegram.telegram_album:ALBUM_LIMIT",
                                        )
                                        .await?,
                                )
                                .await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    );
                }
                all_4
            })
        } else {
            list(vec![])
        };
        let mut stack = Val::None;
        let mut media = Val::None;
        let mut opened = Val::None;
        let mut sent = Val::None;
        let mut err = Val::None;
        let mut each_delivered = Val::None;
        let mut each_ambiguous = Val::None;
        let mut each_7 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([chunks.clone()])).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let chunk_idx = part_9;
            let chunk = part_10;
            if (ordered(world, &human_delay, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                && (ordered(world, &chunk_idx, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                world
                    .wait(call(world, "asyncio:sleep", Args::new([human_delay.clone()])).await?)
                    .await?;
            }
            let scope_11 = call(world, "contextlib:ExitStack", Args::default()).await?;
            let entered_13 = enter(world, &scope_11).await?;
            let done_12 = block(async {
stack = entered_13;
let [part_14, part_15, part_16] = unpack(world, &call(world, "plugins.platforms.telegram.telegram_album:_open_chunk", Args::new([adapter.clone(), stack.clone(), chunk.clone(), inputmediaphoto.clone(), failed.clone()])).await?).await?;
media = part_14;
opened = part_15;
sent = part_16;
if !world.is_true(&media).await? {
return Ok(Flow::Continue);
}
world.call(&world.look_up("plugins.platforms.telegram.telegram_album:logger").await?, "info", Args::new([text("[%s] Sending media group of %d photo(s) (chunk %d/%d)"), world.get(&adapter, "name").await?, call(world, "builtins:len", Args::new([media.clone()])).await?, op(world, Op::Add, &chunk_idx, &Val::Int(1)).await?, call(world, "builtins:len", Args::new([chunks.clone()])).await?])).await?;
let mut done_17 = block(async {
metadata = world.wait(call(world, "plugins.platforms.telegram.telegram_album:_send_chunk", Args::new([adapter.clone(), chat_id.clone(), media.clone(), opened.clone(), metadata.clone()])).await?).await?;
delivered = Val::Bool(true);
return Ok(Flow::Continue);
}).await;
if let Err(error_18) = &done_17 {
let error_18 = error_18.clone();
if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
err = Val::from(error_18.clone());
done_17 = block(async {
if world.is_true(&call(world, "plugins.platforms.telegram.telegram_album:reply_lost", Args::new([err.clone()])).await?).await? {
world.call(&world.look_up("plugins.platforms.telegram.telegram_album:logger").await?, "warning", Args::new([text("[%s] send_media_group reply lost (chunk %d/%d); not resending, it may have been posted: %s"), world.get(&adapter, "name").await?, op(world, Op::Add, &chunk_idx, &Val::Int(1)).await?, call(world, "builtins:len", Args::new([chunks.clone()])).await?, world.call(&redact, "__call__", Args::new([err.clone()])).await?]).with("exc_info", error_18.clone())).await?;
let value_19 = Val::Bool(true);
ambiguous = value_19.clone();
delivered = value_19.clone();
return Ok(Flow::Continue);
}
world.call(&world.look_up("plugins.platforms.telegram.telegram_album:logger").await?, "warning", Args::new([text("[%s] send_media_group refused (chunk %d/%d), falling back to per-image: %s"), world.get(&adapter, "name").await?, op(world, Op::Add, &chunk_idx, &Val::Int(1)).await?, call(world, "builtins:len", Args::new([chunks.clone()])).await?, world.call(&redact, "__call__", Args::new([err.clone()])).await?]).with("exc_info", error_18.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
match done_17? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
            match leave(world, &scope_11, done_12).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world.is_true(&per_photo_fallback).await? {
                let [part_20, part_21] = unpack(
                    world,
                    &world
                        .wait(
                            call(
                                world,
                                "plugins.platforms.telegram.telegram_album:_send_each",
                                Args::new([
                                    adapter.clone(),
                                    chat_id.clone(),
                                    sent.clone(),
                                    metadata.clone(),
                                    human_delay.clone(),
                                    failed.clone(),
                                    deferred.clone(),
                                    linked.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?,
                )
                .await?;
                each_delivered = part_20;
                each_ambiguous = part_21;
                let [part_24, part_25] = unpack(
                    world,
                    &Val::tuple([
                        {
                            let first_22 = delivered.clone();
                            if world.is_true(&first_22).await? {
                                first_22
                            } else {
                                each_delivered.clone()
                            }
                        },
                        {
                            let first_23 = ambiguous.clone();
                            if world.is_true(&first_23).await? {
                                first_23
                            } else {
                                each_ambiguous.clone()
                            }
                        },
                    ]),
                )
                .await?;
                delivered = part_24;
                ambiguous = part_25;
            } else {
                refused = change(
                    world,
                    Op::Add,
                    &refused,
                    &op(
                        world,
                        Op::Add,
                        &sent,
                        &list({
                            let mut all_26 = Vec::new();
                            let mut each_27 = Each::of(
                                world,
                                &item(
                                    world,
                                    &chunks,
                                    &slice(
                                        world,
                                        op(world, Op::Add, &chunk_idx, &Val::Int(1)).await?,
                                        Val::None,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_28) = each_27.next(world).await? {
                                let later = thing_28;
                                let mut each_29 = Each::of(world, &later).await?;
                                while let Some(thing_30) = each_29.next(world).await? {
                                    let photo = thing_30;
                                    all_26.push(photo.clone());
                                }
                            }
                            all_26
                        }),
                    )
                    .await?,
                )
                .await?;
                break;
            }
        }
        if !world.is_true(&chunks).await? {
            if world.is_true(&per_photo_fallback).await? {
                let [part_31, part_32] = unpack(
                    world,
                    &world
                        .wait(
                            call(
                                world,
                                "plugins.platforms.telegram.telegram_album:_send_each",
                                Args::new([
                                    adapter.clone(),
                                    chat_id.clone(),
                                    photos.clone(),
                                    metadata.clone(),
                                    human_delay.clone(),
                                    failed.clone(),
                                    deferred.clone(),
                                    linked.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?,
                )
                .await?;
                each_delivered = part_31;
                each_ambiguous = part_32;
                let [part_35, part_36] = unpack(
                    world,
                    &Val::tuple([
                        {
                            let first_33 = delivered.clone();
                            if world.is_true(&first_33).await? {
                                first_33
                            } else {
                                each_delivered.clone()
                            }
                        },
                        {
                            let first_34 = ambiguous.clone();
                            if world.is_true(&first_34).await? {
                                first_34
                            } else {
                                each_ambiguous.clone()
                            }
                        },
                    ]),
                )
                .await?;
                delivered = part_35;
                ambiguous = part_36;
            } else {
                refused = call(world, "builtins:list", Args::new([photos.clone()])).await?;
            }
        }
        let detail = if world.is_true(&failed).await?
            || world.is_true(&linked).await?
            || world.is_true(&refused).await?
            || world.is_true(&ambiguous).await?
        {
            {
                let new_37 = NewDict::default();
                new_37.put(text("failed"), failed.clone());
                new_37.put(text("deferred"), deferred.clone());
                new_37.put(text("linked"), linked.clone());
                new_37.put(text("refused"), refused.clone());
                new_37.put(text("ambiguous"), ambiguous.clone());
                new_37.done()
            }
        } else {
            Val::None
        };
        let error = if world.is_true(&delivered).await? || world.is_true(&refused).await? {
            Val::None
        } else {
            op(
                world,
                Op::Add,
                &text("all images failed to send"),
                &if world.is_true(&failed).await? {
                    {
                        let mut shown_38 = String::new();
                        shown_38.push_str(": ");
                        shown_38 += &shown(
                            world,
                            &item(
                                world,
                                &item(world, &failed, &Val::Int(0)).await?,
                                &Val::Int(1),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_38)
                    }
                } else {
                    text("")
                },
            )
            .await?
        };
        call(
            world,
            "plugins.platforms.telegram.telegram_album:SendResult",
            Args::default()
                .with("success", delivered.clone())
                .with("error", error.clone())
                .with("raw_response", detail.clone()),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_album:send_photo_album",
    send_photo_album
)];
