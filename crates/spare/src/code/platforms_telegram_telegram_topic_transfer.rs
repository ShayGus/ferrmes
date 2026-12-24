//! `plugins.platforms.telegram.telegram_topic_transfer` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_topic_transfer:apply_root_dm_topic_transfer`
fn apply_root_dm_topic_transfer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let event = locals.take("event");
        let transfer = call(
            world,
            "builtins:getattr",
            Args::new([adapter.clone(), text("_topic_transfer_fn"), Val::None]),
        )
        .await?;
        let source = call(
            world,
            "builtins:getattr",
            Args::new([event.clone(), text("source"), Val::None]),
        )
        .await?;
        if transfer.is_none()
            || source.is_none()
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([source.clone(), text("chat_type"), Val::None]),
                )
                .await?,
                &text("dm"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        event.clone(),
                        text("allow_gateway_control"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            call(world, "plugins.platforms.telegram.telegram_topic_transfer:coerce_plaintext_gateway_command", Args::new([event.clone()])).await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([event.clone(), text("internal"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
            || world
                .is_true(&world.call(&event, "get_command", Args::default()).await?)
                .await?
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(
                                        &{
                                            let first_2 = world.get(&event, "metadata").await?;
                                            if world.is_true(&first_2).await? {
                                                first_2
                                            } else {
                                                NewDict::default().done()
                                            }
                                        },
                                        "get",
                                        Args::new([text("gateway_session_key")]),
                                    )
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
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
        {
            return Ok(Val::None);
        }
        if world.is_true(&world.wait(call(world, "plugins.platforms.telegram.telegram_topic_transfer:authorization_ready", Args::new([adapter.clone()])).await?).await?).await? && matches!(world.call(&adapter, "_is_sender_authorized", Args::new([world.get(&source, "user_id").await?, world.get(&source, "chat_type").await?, world.get(&source, "chat_id").await?])).await?, Val::Bool(false)) {
return Ok(Val::None);
}
        let mut decided = Val::None;
        let mut done_3 = block(async {
            decided = world
                .wait(
                    world
                        .call(&transfer, "__call__", Args::new([source.clone()]))
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up(
                                    "plugins.platforms.telegram.telegram_topic_transfer:logger",
                                )
                                .await?,
                            "debug",
                            Args::new([text("telegram topic transfer hook failed")])
                                .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&decided).await? {
            return Ok(Val::None);
        }
        let [part_5, part_6] = unpack(world, &decided).await?;
        let thread_id = part_5;
        let created = part_6;
        if !world.is_true(&created).await? {
            world
                .set(
                    &event,
                    "source",
                    call(
                        world,
                        "plugins.platforms.telegram.telegram_topic_transfer:replace_source",
                        Args::new([source.clone()]).with(
                            "thread_id",
                            call(world, "builtins:str", Args::new([thread_id.clone()])).await?,
                        ),
                    )
                    .await?,
                )
                .await?;
        } else {
            world
                .set(
                    &event,
                    "source",
                    call(
                        world,
                        "plugins.platforms.telegram.telegram_topic_transfer:replace_source",
                        Args::new([source.clone()])
                            .with(
                                "thread_id",
                                call(world, "builtins:str", Args::new([thread_id.clone()])).await?,
                            )
                            .with("message_id", Val::None),
                    )
                    .await?,
                )
                .await?;
            world.set(&event, "reply_anchor_override", text("")).await?;
        }
        call(
            world,
            "plugins.platforms.telegram.telegram_topic_transfer:apply_topic_prompt_inputs",
            Args::new([adapter.clone(), event.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_topic_transfer:apply_root_dm_topic_transfer",
    apply_root_dm_topic_transfer
)];
