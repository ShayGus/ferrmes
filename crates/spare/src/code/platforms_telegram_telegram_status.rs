//! `plugins.platforms.telegram.telegram_status` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_status:send_or_update_status`
fn send_or_update_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let status_key = locals.take("status_key");
        let content = locals.take("content");
        let metadata = locals.take("metadata");
        let key = Val::tuple([
            call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
            call(world, "builtins:str", Args::new([status_key.clone()])).await?,
        ]);
        let mut lock = world
            .call(
                &world.get(&adapter, "_status_locks").await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if lock.is_none() {
            lock = call(world, "asyncio:Lock", Args::default()).await?;
            let new_1 = lock.clone();
            put_item(
                world,
                &world.get(&adapter, "_status_locks").await?,
                &key,
                new_1,
            )
            .await?;
        }
        let scope_2 = lock.clone();
        enter_async(world, &scope_2).await?;
        let done_3 = block(async {
            let cached_id = world
                .call(
                    &world.get(&adapter, "_status_message_ids").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            let mut result = Val::None;
            if !cached_id.is_none() {
                result = world
                    .wait(
                        world
                            .call(
                                &adapter,
                                "edit_message",
                                Args::new([chat_id.clone(), cached_id.clone(), content.clone()])
                                    .with("finalize", Val::Bool(true))
                                    .with("metadata", metadata.clone()),
                            )
                            .await?,
                    )
                    .await?;
                if world.is_true(&world.get(&result, "success").await?).await? {
                    if world
                        .is_true(&world.get(&result, "message_id").await?)
                        .await?
                        && (equal(
                            world,
                            &world
                                .call(
                                    &world.get(&adapter, "_status_message_ids").await?,
                                    "get",
                                    Args::new([key.clone()]),
                                )
                                .await?,
                            &cached_id,
                        )
                        .await?)
                    {
                        let new_4 = call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&result, "message_id").await?]),
                        )
                        .await?;
                        put_item(
                            world,
                            &world.get(&adapter, "_status_message_ids").await?,
                            &key,
                            new_4,
                        )
                        .await?;
                    }
                    return Ok(Flow::Return(result.clone()));
                }
                world
                    .call(
                        &world.get(&adapter, "_status_message_ids").await?,
                        "pop",
                        Args::new([key.clone(), Val::None]),
                    )
                    .await?;
            }
            result = world
                .wait(
                    world
                        .call(
                            &adapter,
                            "send",
                            Args::new([chat_id.clone(), content.clone()])
                                .with("metadata", metadata.clone()),
                        )
                        .await?,
                )
                .await?;
            if world.is_true(&world.get(&result, "success").await?).await?
                && world
                    .is_true(&world.get(&result, "message_id").await?)
                    .await?
            {
                if ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&adapter, "_status_message_ids").await?]),
                    )
                    .await?,
                    &world.get(&adapter, "_STATUS_MESSAGE_IDS_MAX").await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    let mut each_5 = Each::of(
                        world,
                        &item(
                            world,
                            &call(
                                world,
                                "builtins:list",
                                Args::new([world.get(&adapter, "_status_message_ids").await?]),
                            )
                            .await?,
                            &slice(
                                world,
                                Val::None,
                                op(
                                    world,
                                    Op::Floor,
                                    &world.get(&adapter, "_STATUS_MESSAGE_IDS_MAX").await?,
                                    &Val::Int(2),
                                )
                                .await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let stale = thing_6;
                        world
                            .call(
                                &world.get(&adapter, "_status_message_ids").await?,
                                "pop",
                                Args::new([stale.clone(), Val::None]),
                            )
                            .await?;
                    }
                }
                let new_7 = call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&result, "message_id").await?]),
                )
                .await?;
                put_item(
                    world,
                    &world.get(&adapter, "_status_message_ids").await?,
                    &key,
                    new_7,
                )
                .await?;
            }
            return Ok(Flow::Return(result.clone()));
        })
        .await;
        match leave_async(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_status:send_or_update_status",
    send_or_update_status
)];
