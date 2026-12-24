//! `plugins.platforms.telegram.callback_answer` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.callback_answer:is_stale_query_error`
fn is_stale_query_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let text_ = world
            .call(
                &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("plugins.platforms.telegram.callback_answer:_STALE_QUERY_PHRASES")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let phrase = thing_4;
                if (contains(world, &text_, &phrase).await?) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Ok(Val::Bool(false));
        }
        let mut badrequest = Val::None;
        let mut done_5 = block(async {
            badrequest = world.look_up("telegram.error:BadRequest").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:ImportError")?).await? {
                done_5 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(world.is_instance(&exc, &badrequest).await?))
    })
}

/// `plugins.platforms.telegram.callback_answer:answer_or_note`
fn answer_or_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let query = locals.take("query");
        let text_ = locals.take("text");
        let message = call(
            world,
            "builtins:getattr",
            Args::new([query.clone(), text("message"), Val::None]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .wait(
                        call(
                            world,
                            "plugins.platforms.telegram.callback_answer:answer_callback",
                            Args::new([query.clone(), text_.clone()]),
                        )
                        .await?,
                    )
                    .await?,
            )
            .await?
            || (call(
                world,
                "builtins:getattr",
                Args::new([message.clone(), text("chat_id"), Val::None]),
            )
            .await?
            .is_none())
        {
            return Ok(Val::None);
        }
        let thread_id = call(
            world,
            "builtins:getattr",
            Args::new([message.clone(), text("message_thread_id"), Val::None]),
        )
        .await?;
        let in_topic = Val::Bool(
            !thread_id.is_none()
                && matches!(
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([message.clone(), text("is_topic_message"), Val::Bool(false)])
                    )
                    .await?,
                    Val::Bool(true)
                ),
        );
        let mut done_1 = block(async {
            world
                .wait(
                    world
                        .call(
                            &adapter,
                            "_send_control_message",
                            Args::new([
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([world.get(&message, "chat_id").await?]),
                                )
                                .await?,
                                text_.clone(),
                            ])
                            .with("parse_mode", Val::None)
                            .with(
                                "thread_id",
                                if world.is_true(&in_topic).await? {
                                    call(world, "builtins:str", Args::new([thread_id.clone()]))
                                        .await?
                                } else {
                                    Val::None
                                },
                            )
                            .with("metadata", Val::None),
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
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.callback_answer:logger")
                                .await?,
                            "debug",
                            Args::new([text("[Telegram] expired-tap chat note could not be sent")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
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

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.callback_answer:is_stale_query_error",
        is_stale_query_error
    ),
    code!(
        "plugins.platforms.telegram.callback_answer:answer_or_note",
        answer_or_note
    ),
];
