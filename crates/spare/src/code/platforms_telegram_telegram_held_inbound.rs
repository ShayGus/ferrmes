//! `plugins.platforms.telegram.telegram_held_inbound` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin.stop_inbound`
fn telegram_held_inbound_mixin_stop_inbound(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let updater_stop_timeout = world
            .look_up("plugins.platforms.telegram.adapter:_UPDATER_STOP_TIMEOUT")
            .await?;
        let await_with_thread_deadline = world
            .look_up("plugins.platforms.telegram.adapter:_await_with_thread_deadline")
            .await?;
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
            || world
                .is_true(&world.get(&this, "_webhook_mode").await?)
                .await?
        {
            return Ok(Val::None);
        }
        world
            .set(&this, "_polling_teardown_started", Val::Bool(true))
            .await?;
        world
            .set(&this, "_polling_progress_accepting", Val::Bool(false))
            .await?;
        world
            .set(
                &this,
                "_polling_generation",
                op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), text("_polling_generation"), Val::Int(0)]),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_polling_progress_event",
                call(world, "asyncio:Event", Args::default()).await?,
            )
            .await?;
        let updater = if world.is_true(&world.get(&this, "_app").await?).await? {
            call(
                world,
                "builtins:getattr",
                Args::new([world.get(&this, "_app").await?, text("updater"), Val::None]),
            )
            .await?
        } else {
            Val::None
        };
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([updater.clone(), text("running"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            world
                .wait(
                    world
                        .call(
                            &await_with_thread_deadline,
                            "__call__",
                            Args::new([world.call(&updater, "stop", Args::default()).await?])
                                .with("timeout", updater_stop_timeout.clone())
                                .with("label", text("stop_inbound")),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._hold_inbound_event`
fn telegram_held_inbound_mixin_hold_inbound_event(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let where_ = locals.take("where");
        let schedule = locals.take("schedule");
        if world
            .is_true(
                &world
                    .call(&this, "_is_permanent_fatal", Args::default())
                    .await?,
            )
            .await?
        {
            world.call(&world.look_up("plugins.platforms.telegram.telegram_held_inbound:logger").await?, "warning", Args::new([text("[Telegram] Discarding inbound under non-retryable fatal (%s, %d chars)"), where_.clone(), call(world, "builtins:len", Args::new([{ let first_1 = call(world, "builtins:getattr", Args::new([event.clone(), text("text"), Val::None])).await?;
if world.is_true(&first_1).await? { first_1 } else { text("") } }])).await?])).await?;
            return Ok(Val::None);
        }
        let successor = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_held_inbound_successor"), Val::None]),
        )
        .await?;
        let target = if !successor.is_none() {
            world.call(&successor, "__call__", Args::default()).await?
        } else {
            Val::None
        };
        if !target.is_none() {
            world.call(&this, "_accept_update", Args::default()).await?;
            world
                .call(
                    &target,
                    "_adopt_held_event",
                    Args::new([event.clone()])
                        .with("where", {
                            let mut shown_2 = String::new();
                            shown_2 += &shown(world, &where_, ' ', "").await?;
                            shown_2.push_str("-forwarded");
                            Val::from(shown_2)
                        })
                        .with("schedule", schedule.clone()),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut held = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_held_inbound_events"), Val::None]),
        )
        .await?;
        if held.is_none() {
            let value_3 = list(vec![]);
            world
                .set(&this, "_held_inbound_events", value_3.clone())
                .await?;
            held = value_3.clone();
        }
        if {
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &held).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let existing = thing_7;
                if (is_same(&existing, &event)) {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        } {
            return Ok(Val::None);
        }
        let max_n = call(
            world,
            "builtins:int",
            Args::new([{
                let first_8 = call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), text("HELD_INBOUND_MAX"), Val::Int(64)]),
                )
                .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    Val::Int(64)
                }
            }]),
        )
        .await?;
        while ordered(
            world,
            &call(world, "builtins:len", Args::new([held.clone()])).await?,
            &max_n,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            let dropped = world.call(&held, "pop", Args::new([Val::Int(0)])).await?;
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.telegram_held_inbound:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("[Telegram] Held-inbound queue full (%d); dropping oldest (%d chars)"),
                        max_n.clone(),
                        call(
                            world,
                            "builtins:len",
                            Args::new([{
                                let first_9 = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([dropped.clone(), text("text"), Val::None]),
                                )
                                .await?;
                                if world.is_true(&first_9).await? {
                                    first_9
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        call(
            world,
            "plugins.platforms.telegram.telegram_held_inbound:_insert_by_arrival",
            Args::new([held.clone(), event.clone()]),
        )
        .await?;
        world.call(&this, "_accept_update", Args::default()).await?;
        world
            .call(
                &world
                    .look_up("plugins.platforms.telegram.telegram_held_inbound:logger")
                    .await?,
                "warning",
                Args::new([
                    text("[Telegram] Holding inbound (%s, %d chars, queue=%d)%s"),
                    where_.clone(),
                    call(
                        world,
                        "builtins:len",
                        Args::new([{
                            let first_10 = call(
                                world,
                                "builtins:getattr",
                                Args::new([event.clone(), text("text"), Val::None]),
                            )
                            .await?;
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    call(world, "builtins:len", Args::new([held.clone()])).await?,
                    if world
                        .is_true(
                            &world
                                .call(&this, "_should_drop_delayed_delivery", Args::default())
                                .await?,
                        )
                        .await?
                    {
                        text(" - will redispatch on reconnect")
                    } else {
                        if world.is_true(&schedule).await? {
                            text(" - scheduling redispatch")
                        } else {
                            text("")
                        }
                    },
                ]),
            )
            .await?;
        if world.is_true(&schedule).await?
            && !(world
                .is_true(
                    &world
                        .call(&this, "_should_drop_delayed_delivery", Args::default())
                        .await?,
                )
                .await?)
        {
            world
                .call(&this, "_schedule_held_inbound_redispatch", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._adopt_held_event`
fn telegram_held_inbound_mixin_adopt_held_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let where_ = locals.take("where");
        let schedule = locals.take("schedule");
        if !call(
            world,
            "builtins:getattr",
            Args::new([event.clone(), text("source"), Val::None]),
        )
        .await?
        .is_none()
        {
            let new_1 = call(world, "weakref:ref", Args::new([this.clone()])).await?;
            world
                .set(
                    &world.get(&event, "source").await?,
                    "_transport_adapter_ref",
                    new_1,
                )
                .await?;
        }
        world
            .call(
                &this,
                "_hold_inbound_event",
                Args::new([event.clone()])
                    .with("where", where_.clone())
                    .with("schedule", schedule.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._rehold_from`
fn telegram_held_inbound_mixin_rehold_from(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let events = locals.take("events");
        let idx = locals.take("idx");
        let where_ = locals.take("where");
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &events,
                &slice(world, idx.clone(), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let rest = thing_2;
            world
                .call(
                    &this,
                    "_hold_inbound_event",
                    Args::new([rest.clone()])
                        .with("where", where_.clone())
                        .with("schedule", Val::Bool(false)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin.stop_inbound",
        telegram_held_inbound_mixin_stop_inbound
    ),
    code!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._hold_inbound_event",
        telegram_held_inbound_mixin_hold_inbound_event
    ),
    code!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._adopt_held_event",
        telegram_held_inbound_mixin_adopt_held_event
    ),
    code!(
        "plugins.platforms.telegram.telegram_held_inbound:TelegramHeldInboundMixin._rehold_from",
        telegram_held_inbound_mixin_rehold_from
    ),
];
