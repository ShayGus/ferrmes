//! `plugins.platforms.telegram.telegram_send_path_recovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_send_path_recovery:_schedule_recovery_sweep`
fn schedule_recovery_sweep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let runner = call(
            world,
            "builtins:getattr",
            Args::new([adapter.get(), text("gateway_runner"), Val::None]),
        )
        .await?;
        let redeliver = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([
                    runner.clone(),
                    text("_redeliver_failed_obligations_for_platform"),
                    Val::None,
                ]),
            )
            .await?,
        );
        if !(world
            .is_true(&call(world, "builtins:callable", Args::new([redeliver.get()])).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut task = call(
            world,
            "builtins:getattr",
            Args::new([adapter.get(), text("_send_path_recovery_task"), Val::None]),
        )
        .await?;
        if !task.is_none()
            && !(world
                .is_true(&world.call(&task, "done", Args::default()).await?)
                .await?)
        {
            let new_1 = Val::Bool(true);
            world
                .set(&adapter.get(), "_send_path_recovery_rerun", new_1)
                .await?;
            return Ok(Val::None);
        }
        let new_2 = Val::Bool(false);
        world
            .set(&adapter.get(), "_send_path_recovery_rerun", new_2)
            .await?;
        let sweep = world.closure("plugins.platforms.telegram.telegram_send_path_recovery:_schedule_recovery_sweep.<locals>._sweep", &["async"], schedule_recovery_sweep_sweep, vec![], &[("adapter", &adapter), ("redeliver", &redeliver)]);
        let value_3 = world
            .call(
                &call(world, "asyncio:get_running_loop", Args::default()).await?,
                "create_task",
                Args::new([world.call(&sweep, "__call__", Args::default()).await?]).with("name", {
                    let mut shown_4 = String::new();
                    shown_4.push_str("telegram-send-path-recovery:");
                    shown_4 +=
                        &shown(world, &world.get(&adapter.get(), "name").await?, ' ', "").await?;
                    Val::from(shown_4)
                }),
            )
            .await?;
        task = value_3.clone();
        let new_5 = value_3.clone();
        world
            .set(&adapter.get(), "_send_path_recovery_task", new_5)
            .await?;
        world
            .call(
                &world.get(&adapter.get(), "_background_tasks").await?,
                "add",
                Args::new([task.clone()]),
            )
            .await?;
        world
            .call(
                &task,
                "add_done_callback",
                Args::new([world
                    .get(&adapter.get(), "_background_tasks.discard")
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.telegram_send_path_recovery:_schedule_recovery_sweep.<locals>._sweep`
fn schedule_recovery_sweep_sweep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let redeliver = locals.shared("redeliver");
        loop {
            world.wait(call(world, "asyncio:sleep", Args::new([world.look_up("plugins.platforms.telegram.telegram_send_path_recovery:_SWEEP_SETTLE_SECONDS").await?])).await?).await?;
            let new_1 = Val::Bool(false);
            world
                .set(&adapter.get(), "_send_path_recovery_rerun", new_1)
                .await?;
            if world
                .is_true(&world.get(&adapter.get(), "send_path_degraded").await?)
                .await?
                || !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([adapter.get(), text("_running"), Val::Bool(false)]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Ok(Val::None);
            }
            let delivered = world
                .wait(
                    world
                        .call(
                            &redeliver.get(),
                            "__call__",
                            Args::new([world.get(&adapter.get(), "platform").await?]).with(
                                "profile",
                                call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([adapter.get(), text("_owner_profile"), Val::None]),
                                )
                                .await?,
                            ),
                        )
                        .await?,
                )
                .await?;
            if world.is_true(&delivered).await? {
                world.call(&world.look_up("plugins.platforms.telegram.telegram_send_path_recovery:logger").await?, "info", Args::new([text("[%s] Redelivered %d final(s) refused while the send path was degraded"), world.get(&adapter.get(), "name").await?, delivered.clone()])).await?;
            }
            if !(world
                .is_true(
                    &world
                        .get(&adapter.get(), "_send_path_recovery_rerun")
                        .await?,
                )
                .await?)
            {
                return Ok(Val::None);
            }
        }
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_send_path_recovery:_schedule_recovery_sweep",
    schedule_recovery_sweep
)];
