//! `plugins.platforms.telegram.telegram_text_photo_pairing` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_text_photo_pairing:absorb_claimed_text`
fn absorb_claimed_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let msg = locals.take("msg");
        let event = locals.take("event");
        let claim = world
            .call(
                &call(
                    world,
                    "plugins.platforms.telegram.telegram_text_photo_pairing:_claims",
                    Args::new([adapter.clone()]),
                )
                .await?,
                "get",
                Args::new([call(world, "builtins:id", Args::new([msg.clone()])).await?]),
            )
            .await?;
        if claim.is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3] = unpack(world, &claim).await?;
        let key = part_1;
        let pending = part_2;
        let _done = part_3;
        let routed = call(world, "copy:copy", Args::new([event.clone()])).await?;
        if (!is_same(
            &world
                .call(
                    &world.get(&adapter, "_pending_text_batches").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?,
            &pending,
        )) || (!equal(
            world,
            &world
                .call(&adapter, "_text_batch_key", Args::new([routed.clone()]))
                .await?,
            &key,
        )
        .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "plugins.platforms.telegram.telegram_text_photo_pairing:adopt_routing",
            Args::new([event.clone(), routed.clone()]),
        )
        .await?;
        world
            .call(
                &world.get(&adapter, "_pending_text_batches").await?,
                "pop",
                Args::new([key.clone(), Val::None]),
            )
            .await?;
        let task = world
            .call(
                &world.get(&adapter, "_pending_text_batch_tasks").await?,
                "pop",
                Args::new([key.clone(), Val::None]),
            )
            .await?;
        if !task.is_none()
            && !(world
                .is_true(&world.call(&task, "done", Args::default()).await?)
                .await?)
        {
            world.call(&task, "cancel", Args::default()).await?;
        }
        world
            .set(
                &event,
                "text",
                call(
                    world,
                    "plugins.platforms.telegram.telegram_text_photo_pairing:with_comment",
                    Args::new([
                        adapter.clone(),
                        world.get(&pending, "text").await?,
                        world.get(&event, "text").await?,
                    ]),
                )
                .await?,
            )
            .await?;
        if contains(
            world,
            &world.get(&event, "__dict__").await?,
            &world
                .look_up("plugins.platforms.telegram.telegram_text_photo_pairing:CAPTION_TEXT_ATTR")
                .await?,
        )
        .await?
        {
            let new_4 = call(world, "plugins.platforms.telegram.telegram_text_photo_pairing:with_comment", Args::new([adapter.clone(), world.get(&pending, "text").await?, item(world, &world.get(&event, "__dict__").await?, &world.look_up("plugins.platforms.telegram.telegram_text_photo_pairing:CAPTION_TEXT_ATTR").await?).await?])).await?;
            put_item(
                world,
                &world.get(&event, "__dict__").await?,
                &world
                    .look_up(
                        "plugins.platforms.telegram.telegram_text_photo_pairing:CAPTION_TEXT_ATTR",
                    )
                    .await?,
                new_4,
            )
            .await?;
        }
        world
            .call(
                &event,
                "absorb_reply_expected",
                Args::new([pending.clone()]),
            )
            .await?;
        if world
            .is_true(&world.get(&pending, "reply_to_message_id").await?)
            .await?
            && !(world
                .is_true(&world.get(&event, "reply_to_message_id").await?)
                .await?)
        {
            let mut each_5 = Each::of(
                world,
                &Val::tuple([
                    text("reply_to_message_id"),
                    text("reply_to_text"),
                    text("reply_to_author_id"),
                    text("reply_to_author_name"),
                    text("reply_to_is_own_message"),
                ]),
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let attr = thing_6;
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        event.clone(),
                        attr.clone(),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([pending.clone(), attr.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_text_photo_pairing:tracking_media_items`
fn tracking_media_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handler = locals.shared("handler");
        let wrapper = world.call(&call(world, "functools:wraps", Args::new([handler.get()])).await?, "__call__", Args::new([world.closure("plugins.platforms.telegram.telegram_text_photo_pairing:tracking_media_items.<locals>.wrapper", &["async"], tracking_media_items_wrapper, vec![Param { name: "adapter", kind: "", default: None }, Param { name: "update", kind: "", default: None }, Param { name: "context", kind: "", default: None }], &[("handler", &handler)])])).await?;
        call(
            world,
            "plugins.platforms.telegram.telegram_text_photo_pairing:tracking_album_items",
            Args::new([wrapper.clone()]),
        )
        .await
    })
}

/// `plugins.platforms.telegram.telegram_text_photo_pairing:tracking_media_items.<locals>.wrapper`
fn tracking_media_items_wrapper(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let update = locals.take("update");
        let context = locals.take("context");
        let handler = locals.shared("handler");
        let msg = world
            .call(
                &adapter,
                "_effective_update_message",
                Args::new([update.clone()]),
            )
            .await?;
        let done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .wait(
                        world
                            .call(
                                &handler.get(),
                                "__call__",
                                Args::new([adapter.clone(), update.clone(), context.clone()]),
                            )
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        let end_2 = block(async {
            let claim = if !msg.is_none() {
                world
                    .call(
                        &call(
                            world,
                            "plugins.platforms.telegram.telegram_text_photo_pairing:_claims",
                            Args::new([adapter.clone()]),
                        )
                        .await?,
                        "pop",
                        Args::new([
                            call(world, "builtins:id", Args::new([msg.clone()])).await?,
                            Val::None,
                        ]),
                    )
                    .await?
            } else {
                Val::None
            };
            if !claim.is_none() {
                world
                    .call(
                        &item(world, &claim, &Val::Int(2)).await?,
                        "set",
                        Args::default(),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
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

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_text_photo_pairing:absorb_claimed_text",
        absorb_claimed_text
    ),
    code!(
        "plugins.platforms.telegram.telegram_text_photo_pairing:tracking_media_items",
        tracking_media_items
    ),
    code!(
        "plugins.platforms.telegram.telegram_text_photo_pairing:tracking_media_items.<locals>.wrapper",
        tracking_media_items_wrapper
    ),
];
