//! `plugins.platforms.telegram.telegram_status_indicator` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_status_indicator:_capture_original`
fn capture_original(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let bot = locals.take("bot");
        let live = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([
                    world
                        .wait(
                            world
                                .call(&bot, "get_my_short_description", Args::default())
                                .await?,
                        )
                        .await?,
                    text("short_description"),
                    text(""),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        let data = call(
            world,
            "plugins.platforms.telegram.telegram_status_indicator:_captures",
            Args::new([adapter.clone()]),
        )
        .await?;
        let entry = {
            let first_2 = world
                .call(
                    &data,
                    "get",
                    Args::new([call(
                        world,
                        "plugins.platforms.telegram.telegram_status_indicator:_bot_key",
                        Args::new([bot.clone()]),
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.telegram.telegram_status_indicator:_is_ours",
                    Args::new([adapter.clone(), entry.clone(), live.clone()]),
                )
                .await?,
            )
            .await?)
        {
            put_item(world, &entry, &text("original"), live.clone()).await?;
        }
        put_item(
            world,
            &entry,
            &text("written"),
            call(
                world,
                "builtins:sorted",
                Args::new([set(world, {
                    let mut all_3 = Vec::new();
                    all_3.extend(
                        world
                            .items(
                                &world
                                    .call(
                                        &entry,
                                        "get",
                                        Args::new([text("written"), Val::tuple([])]),
                                    )
                                    .await?,
                            )
                            .await?,
                    );
                    all_3.push(
                        call(
                            world,
                            "plugins.platforms.telegram.telegram_status_indicator:_status_text",
                            Args::new([adapter.clone(), Val::Bool(true)]),
                        )
                        .await?,
                    );
                    all_3.push(
                        call(
                            world,
                            "plugins.platforms.telegram.telegram_status_indicator:_status_text",
                            Args::new([adapter.clone(), Val::Bool(false)]),
                        )
                        .await?,
                    );
                    all_3
                })
                .await?]),
            )
            .await?,
        )
        .await?;
        let new_4 = entry.clone();
        put_item(
            world,
            &data,
            &call(
                world,
                "plugins.platforms.telegram.telegram_status_indicator:_bot_key",
                Args::new([bot.clone()]),
            )
            .await?,
            new_4,
        )
        .await?;
        call(
            world,
            "plugins.platforms.telegram.telegram_status_indicator:_write_captures",
            Args::new([adapter.clone(), data.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_status_indicator:_restore_original`
fn restore_original(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let bot = locals.take("bot");
        let data = call(
            world,
            "plugins.platforms.telegram.telegram_status_indicator:_captures",
            Args::new([adapter.clone()]),
        )
        .await?;
        let entry = world
            .call(
                &data,
                "get",
                Args::new([call(
                    world,
                    "plugins.platforms.telegram.telegram_status_indicator:_bot_key",
                    Args::new([bot.clone()]),
                )
                .await?]),
            )
            .await?;
        if !(world
            .is_instance(&entry, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let live = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([
                    world
                        .wait(
                            world
                                .call(&bot, "get_my_short_description", Args::default())
                                .await?,
                        )
                        .await?,
                    text("short_description"),
                    text(""),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        let original = world
            .call(&entry, "get", Args::new([text("original")]))
            .await?;
        if world
            .is_instance(&original, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "plugins.platforms.telegram.telegram_status_indicator:_is_ours",
                        Args::new([adapter.clone(), entry.clone(), live.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            world.wait(world.call(&bot, "set_my_short_description", Args::default().with("short_description", item(world, &original, &slice(world, Val::None, world.look_up("plugins.platforms.telegram.telegram_status_indicator:_TELEGRAM_SHORT_DESCRIPTION_CAP").await?, Val::None).await?).await?)).await?).await?;
            world.call(&world.look_up("plugins.platforms.telegram.telegram_status_indicator:logger").await?, "info", Args::new([text("[%s] status_indicator is off: restored the bot's own short description"), world.get(&adapter, "name").await?])).await?;
        }
        remove_item(
            world,
            &data,
            &call(
                world,
                "plugins.platforms.telegram.telegram_status_indicator:_bot_key",
                Args::new([bot.clone()]),
            )
            .await?,
        )
        .await?;
        call(
            world,
            "plugins.platforms.telegram.telegram_status_indicator:_write_captures",
            Args::new([adapter.clone(), data.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_status_indicator:set_status_indicator`
fn set_status_indicator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let online = locals.take("online");
        let bot = world.get(&adapter, "_bot").await?;
        if bot.is_none() {
            return Ok(Val::None);
        }
        let redact_telegram_error_text = world
            .look_up("plugins.platforms.telegram.adapter:_redact_telegram_error_text")
            .await?;
        let enabled = call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([
                    adapter.clone(),
                    text("_status_indicator_enabled"),
                    Val::Bool(false),
                ]),
            )
            .await?]),
        )
        .await?;
        let mut e = Val::None;
        let mut done_1 = block(async {
if !world.is_true(&enabled).await? {
if world.is_true(&online).await? {
world.wait(call(world, "plugins.platforms.telegram.telegram_status_indicator:_restore_original", Args::new([adapter.clone(), bot.clone()])).await?).await?;
}
return Ok(Flow::Return(Val::None));
}
if world.is_true(&online).await? || world.is_true(&call(world, "builtins:getattr", Args::new([adapter.clone(), text("_status_capture_saved"), Val::Bool(false)])).await?).await? {
world.set(&adapter, "_status_capture_saved", Val::Bool(false)).await?;
world.wait(call(world, "plugins.platforms.telegram.telegram_status_indicator:_capture_original", Args::new([adapter.clone(), bot.clone()])).await?).await?;
world.set(&adapter, "_status_capture_saved", Val::Bool(true)).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up(
                                    "plugins.platforms.telegram.telegram_status_indicator:logger",
                                )
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] Bot short description capture/restore failed: %s"),
                                world.get(&adapter, "name").await?,
                                world
                                    .call(
                                        &redact_telegram_error_text,
                                        "__call__",
                                        Args::new([e.clone()]),
                                    )
                                    .await?,
                            ])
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
        if !world.is_true(&enabled).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            adapter.clone(),
                            text("_status_capture_saved"),
                            Val::Bool(false),
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let text_ = call(
            world,
            "plugins.platforms.telegram.telegram_status_indicator:_status_text",
            Args::new([adapter.clone(), online.clone()]),
        )
        .await?;
        let mut done_3 = block(async {
            world
                .wait(
                    world
                        .call(
                            &bot,
                            "set_my_short_description",
                            Args::default().with("short_description", text_.clone()),
                        )
                        .await?,
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.telegram_status_indicator:logger")
                        .await?,
                    "info",
                    Args::new([
                        text("[%s] Set bot status indicator to %r"),
                        world.get(&adapter, "name").await?,
                        text_.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                e = Val::from(error_4.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up(
                                    "plugins.platforms.telegram.telegram_status_indicator:logger",
                                )
                                .await?,
                            "debug",
                            Args::new([
                                text("[%s] Failed to set bot status indicator to %r: %s"),
                                world.get(&adapter, "name").await?,
                                text_.clone(),
                                world
                                    .call(
                                        &redact_telegram_error_text,
                                        "__call__",
                                        Args::new([e.clone()]),
                                    )
                                    .await?,
                            ])
                            .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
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

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_status_indicator:_capture_original",
        capture_original
    ),
    code!(
        "plugins.platforms.telegram.telegram_status_indicator:_restore_original",
        restore_original
    ),
    code!(
        "plugins.platforms.telegram.telegram_status_indicator:set_status_indicator",
        set_status_indicator
    ),
];
