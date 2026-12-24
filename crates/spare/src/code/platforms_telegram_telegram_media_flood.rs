//! `plugins.platforms.telegram.telegram_media_flood` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_media_flood:_keep_private_copy`
fn keep_private_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut tmp_dir = Val::None;
        let mut done_1 = block(async {
            tmp_dir = call(
                world,
                "tempfile:mkdtemp",
                Args::default().with("prefix", text("hermes-tg-flood-")),
            )
            .await?;
            let kept = call(
                world,
                "posixpath:join",
                Args::new([
                    tmp_dir.clone(),
                    call(world, "posixpath:basename", Args::new([path.clone()])).await?,
                ]),
            )
            .await?;
            call(
                world,
                "shutil:copy2",
                Args::new([path.clone(), kept.clone()]),
            )
            .await?;
            return Ok(Flow::Return(kept.clone()));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.telegram_media_flood:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Could not keep a copy of %s for the deferred upload: %s"),
                                call(world, "posixpath:basename", Args::new([path.clone()]))
                                    .await?,
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    if world.is_true(&tmp_dir).await? {
                        call(
                            world,
                            "shutil:rmtree",
                            Args::new([tmp_dir.clone()]).with("ignore_errors", Val::Bool(true)),
                        )
                        .await?;
                    }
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
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_media_flood:_owned_private_copy`
fn owned_private_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let copying = call(
            world,
            "asyncio:ensure_future",
            Args::new([call(
                world,
                "asyncio:to_thread",
                Args::new([
                    world
                        .look_up(
                            "plugins.platforms.telegram.telegram_media_flood:_keep_private_copy",
                        )
                        .await?,
                    source.clone(),
                ]),
            )
            .await?]),
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .wait(call(world, "asyncio:shield", Args::new([copying.clone()])).await?)
                    .await?,
            ));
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
world.call(&copying, "add_done_callback", Args::new([world.look_up("plugins.platforms.telegram.telegram_media_flood:_discard_finished_copy").await?])).await?;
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

/// `plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin._send_media`
fn telegram_media_flood_mixin_send_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let send_fn = locals.shared("send_fn");
        let chat_id = locals.take("chat_id");
        let reply_to = locals.take("reply_to");
        let metadata = locals.shared("metadata");
        let media_label = locals.shared("media_label");
        let reset_media = locals.shared("reset_media");
        let media_kwargs = locals.shared("media_kwargs");
        let media_send_deadline = world
            .look_up("plugins.platforms.telegram.adapter:_MEDIA_SEND_DEADLINE")
            .await?;
        let media_send_read_timeout = world
            .look_up("plugins.platforms.telegram.adapter:_MEDIA_SEND_READ_TIMEOUT")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "plugins.platforms.telegram.telegram_media_flood:scaled_budgets",
                Args::new([
                    call(
                        world,
                        "plugins.platforms.telegram.telegram_media_flood:media_sources",
                        Args::new([media_kwargs.get()]),
                    )
                    .await?,
                    media_send_deadline.clone(),
                    media_send_read_timeout.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let budget = Shared::of(part_1);
        let deadline = Shared::of(part_2);
        let [part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &this.get(),
                    "_media_send_kwargs",
                    Args::new([chat_id.clone(), reply_to.clone(), metadata.get()]),
                )
                .await?,
        )
        .await?;
        let _unused = part_3;
        let kwargs = Shared::of(part_4);
        world.wait(call(world, "plugins.platforms.telegram.telegram_media_flood:send_media_retrying", Args::new([world.closure("plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin._send_media.<locals>.<lambda>", &[], telegram_media_flood_mixin_send_media_lambda, vec![], &[("budget", &budget), ("deadline", &deadline), ("kwargs", &kwargs), ("media_kwargs", &media_kwargs), ("media_label", &media_label), ("metadata", &metadata), ("reset_media", &reset_media), ("self", &this), ("send_fn", &send_fn)]), reset_media.get(), media_label.get()])).await?).await
    })
}

/// `plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin._send_media.<locals>.<lambda>`
fn telegram_media_flood_mixin_send_media_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let budget = locals.shared("budget");
        let deadline = locals.shared("deadline");
        let kwargs = locals.shared("kwargs");
        let media_kwargs = locals.shared("media_kwargs");
        let media_label = locals.shared("media_label");
        let metadata = locals.shared("metadata");
        let reset_media = locals.shared("reset_media");
        let this = locals.shared("self");
        let send_fn = locals.shared("send_fn");
        Ok(world
            .call(
                &this.get(),
                "_send_with_dm_topic_reply_anchor_retry",
                Args::new([
                    send_fn.get(),
                    {
                        let new_1 = NewDict::default();
                        new_1.all(&kwargs.get(), world).await?;
                        new_1.all(&budget.get(), world).await?;
                        new_1.all(&media_kwargs.get(), world).await?;
                        new_1.done()
                    },
                    metadata.get(),
                    media_label.get(),
                ])
                .with("reset_media", reset_media.get())
                .with("deadline", deadline.get()),
            )
            .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_media_flood:_keep_private_copy",
        keep_private_copy
    ),
    code!(
        "plugins.platforms.telegram.telegram_media_flood:_owned_private_copy",
        owned_private_copy
    ),
    code!(
        "plugins.platforms.telegram.telegram_media_flood:TelegramMediaFloodMixin._send_media",
        telegram_media_flood_mixin_send_media
    ),
];
