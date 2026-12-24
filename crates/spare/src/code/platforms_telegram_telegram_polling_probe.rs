//! `plugins.platforms.telegram.telegram_polling_probe` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_polling_probe:TelegramPendingProbeMixin._probe_pending_updates`
fn telegram_pending_probe_mixin_probe_pending_updates(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let bot = locals.take("bot");
        let probe_timeout = locals.take("probe_timeout");
        if world
            .is_true(&world.get(&this, "_teardown_started").await?)
            .await?
            || world
                .is_true(&world.get(&this, "_webhook_mode").await?)
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &world
                    .call(&this, "_recovery_in_flight", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .set(&this, "_polling_not_running_count", Val::Int(0))
                .await?;
            return Ok(Val::Bool(false));
        }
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
        if updater.is_none() {
            world
                .set(&this, "_polling_pending_stuck_count", Val::Int(0))
                .await?;
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([updater.clone(), text("running"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?)
        {
            world
                .set(&this, "_polling_pending_stuck_count", Val::Int(0))
                .await?;
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "_polling_not_running_count").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "_polling_not_running_count", new).await?;
            world.call(&world.look_up("plugins.platforms.telegram.telegram_polling_probe:logger").await?, "warning", Args::new([text("[%s] Telegram polling heartbeat: updater stopped while in polling mode (stuck probe %d/2)"), world.get(&this, "name").await?, world.get(&this, "_polling_not_running_count").await?])).await?;
            if ordered(
                world,
                &world.get(&this, "_polling_not_running_count").await?,
                &Val::Int(2),
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                world
                    .set(&this, "_polling_not_running_count", Val::Int(0))
                    .await?;
                world.call(&this, "_escalate_stuck_consumer", Args::new([text("[%s] Telegram updater is not running (long-poll task gone); triggering polling restart"), text("Telegram updater stopped while in polling mode")])).await?;
                return Ok(Val::Bool(false));
            }
            return Ok(Val::Bool(true));
        }
        world
            .set(&this, "_polling_not_running_count", Val::Int(0))
            .await?;
        let get_webhook_info = call(
            world,
            "builtins:getattr",
            Args::new([bot.clone(), text("get_webhook_info"), Val::None]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([get_webhook_info.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut info = Val::None;
        let mut done_2 = block(async {
            info = world
                .wait(
                    call(
                        world,
                        "asyncio:wait_for",
                        Args::new([
                            world
                                .call(&get_webhook_info, "__call__", Args::default())
                                .await?,
                            probe_timeout.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TimeoutError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let pending = call(
            world,
            "builtins:int",
            Args::new([{
                let first_4 = call(
                    world,
                    "builtins:getattr",
                    Args::new([info.clone(), text("pending_update_count"), Val::Int(0)]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await?;
        if ordered(world, &pending, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            world
                .set(&this, "_polling_pending_stuck_count", Val::Int(0))
                .await?;
            return Ok(Val::Bool(false));
        }
        let own_5 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_5, "_polling_pending_stuck_count").await?,
            &Val::Int(1),
        )
        .await?;
        world
            .set(&own_5, "_polling_pending_stuck_count", new)
            .await?;
        world.call(&world.look_up("plugins.platforms.telegram.telegram_polling_probe:logger").await?, "warning", Args::new([text("[%s] Telegram polling heartbeat: %d update(s) queued but not consumed (stuck probe %d/2)"), world.get(&this, "name").await?, pending.clone(), world.get(&this, "_polling_pending_stuck_count").await?])).await?;
        if ordered(
            world,
            &world.get(&this, "_polling_pending_stuck_count").await?,
            &Val::Int(2),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .set(&this, "_polling_pending_stuck_count", Val::Int(0))
                .await?;
            world.call(&this, "_escalate_stuck_consumer", Args::new([text("[%s] getUpdates consumer appears wedged (queue not draining); triggering polling restart"), text("getUpdates consumer wedged: pending updates not draining")])).await?;
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `plugins.platforms.telegram.telegram_polling_probe:TelegramPendingProbeMixin._note_conflict_quiet_progress`
fn telegram_pending_probe_mixin_note_conflict_quiet_progress(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.take("now");
        let polling_conflict_quiet_period = world
            .look_up("plugins.platforms.telegram.adapter:_POLLING_CONFLICT_QUIET_PERIOD")
            .await?;
        if !(world
            .is_true(&world.get(&this, "_polling_conflict_count").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let since = world.get(&this, "_polling_conflict_quiet_since").await?;
        if since.is_none() {
            world
                .set(&this, "_polling_conflict_quiet_since", now.clone())
                .await?;
        } else if ordered(
            world,
            &op(
                world,
                Op::Sub,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "_polling_conflict_quiet_banked").await?,
                    &now,
                )
                .await?,
                &since,
            )
            .await?,
            &polling_conflict_quiet_period,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .set(&this, "_polling_conflict_count", Val::Int(0))
                .await?;
            let [part_1, part_2] = unpack(world, &Val::tuple([Val::None, Val::Float(0.0)])).await?;
            world
                .set(&this, "_polling_conflict_quiet_since", part_1)
                .await?;
            world
                .set(&this, "_polling_conflict_quiet_banked", part_2)
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_polling_probe:TelegramPendingProbeMixin._probe_pending_updates",
        telegram_pending_probe_mixin_probe_pending_updates
    ),
    code!(
        "plugins.platforms.telegram.telegram_polling_probe:TelegramPendingProbeMixin._note_conflict_quiet_progress",
        telegram_pending_probe_mixin_note_conflict_quiet_progress
    ),
];
