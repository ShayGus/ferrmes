//! `agent.notification_presentation` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.notification_presentation:notification_config_snapshot`
fn notification_config_snapshot(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let effective_user_config = world
            .look_up("gateway.warning_notifications:effective_user_config")
            .await?;
        world
            .call(&effective_user_config, "__call__", Args::default())
            .await
    })
}

/// `agent.notification_presentation:notification_policy_snapshot`
fn notification_policy_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let platform = locals.take("platform");
        let config = locals.take("config");
        let missing = call(world, "builtins:object", Args::default()).await?;
        let saved = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([text("_notification_config"), text("_notification_platform")]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key_2 = thing_3;
                new_1.put(
                    key_2.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), key_2.clone(), missing.clone()]),
                    )
                    .await?,
                );
            }
            new_1.done()
        };
        let done_4 = block(async {
            world
                .set(&agent, "_notification_config", config.clone())
                .await?;
            world
                .set(&agent, "_notification_platform", platform.clone())
                .await?;
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_5 = block(async {
            let mut each_6 =
                Each::of(world, &world.call(&saved, "items", Args::default()).await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let key = part_8;
                let value = part_9;
                if is_same(&value, &missing) {
                    call(
                        world,
                        "builtins:delattr",
                        Args::new([agent.clone(), key.clone()]),
                    )
                    .await?;
                } else {
                    call(
                        world,
                        "builtins:setattr",
                        Args::new([agent.clone(), key.clone(), value.clone()]),
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.notification_presentation:notification_config_snapshot",
        notification_config_snapshot
    ),
    code!(
        "agent.notification_presentation:notification_policy_snapshot",
        notification_policy_snapshot
    ),
];
